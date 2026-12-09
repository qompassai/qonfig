//! Planning: turn a decoded config into a deterministic,
//! inspectable list of steps against a base directory,
//! without mutating anything.
//!
//! A plan is the port's centre of gravity: `config_plan`
//! shows it, `config_apply` executes exactly it, and the
//! TUI scene is drawn from the same config. Planning reads
//! the filesystem (existence, symlink targets) but never
//! writes.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::model::{Config, Task};

/// Walk bounds for `clean` scans.
pub const WALK_DEPTH_MAX: usize = 8;
pub const WALK_ENTRIES_MAX: usize = 16384;

/// What one link entry would do.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum LinkAction {
    /// The format's explicit null: skip this destination.
    SkipNull,
    /// Already a symlink to the intended source.
    AlreadyLinked,
    /// Destination does not exist: create the link.
    Create,
    /// Destination is a symlink elsewhere and `relink`
    /// permits replacing it.
    Relink { current_target: String },
    /// Destination is a real file/dir and `force` permits
    /// replacing it.
    Replace,
    /// Cannot proceed; `reason` names the blocker. An apply
    /// over a plan containing any Blocked step refuses
    /// before mutating anything.
    Blocked { reason: String },
}

/// One planned step.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum PlanStep {
    CreateDir {
        path: String,
        already_exists: bool,
    },
    CleanDir {
        dir: String,
        broken_links: Vec<String>,
    },
    Link {
        dest: String,
        source: Option<String>,
        create_parents: bool,
        relative: bool,
        action: LinkAction,
    },
    Shell {
        command: String,
        description: Option<String>,
        gated: bool,
    },
}

/// A full plan against one base directory.
#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub base_dir: String,
    pub steps: Vec<PlanStep>,
}

impl Plan {
    pub fn blocked_count(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    PlanStep::Link {
                        action: LinkAction::Blocked { .. },
                        ..
                    }
                )
            })
            .count()
    }
}

/// Lexically normalize a path (`.` and `..` resolved
/// without touching the filesystem).
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Expand a leading `~/` against `$HOME`. Destinations in
/// the format are home-relative unless absolute.
pub fn expand_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Ok(home) = std::env::var("HOME")
    {
        return Path::new(&home).join(rest);
    }
    PathBuf::from(path)
}

/// Resolve a destination to an absolute path: absolute
/// stays, `~/` expands, anything else is home-relative.
fn resolve_dest(dest: &str) -> PathBuf {
    let expanded = expand_home(dest);
    if expanded.is_absolute() {
        normalize(&expanded)
    } else if let Ok(home) = std::env::var("HOME") {
        normalize(&Path::new(&home).join(expanded))
    } else {
        normalize(&expanded)
    }
}

/// Find broken symlinks under `dir` whose targets resolve
/// inside `base`. Bounded recursive walk; unreadable
/// entries are skipped, never fatal to a plan.
pub fn find_broken_links(dir: &Path, base: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    let mut visited: usize = 0;
    while let Some((current, depth)) = stack.pop() {
        if depth > WALK_DEPTH_MAX || visited > WALK_ENTRIES_MAX {
            continue;
        }
        let Ok(read) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in read.flatten() {
            visited += 1;
            if visited > WALK_ENTRIES_MAX {
                break;
            }
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() && is_broken_link_into(&path, base) {
                found.push(path);
            } else if file_type.is_dir() {
                stack.push((path, depth + 1));
            }
        }
    }
    found.sort();
    found
}

/// True when `link` is a symlink whose target does not
/// exist and resolves (lexically) inside `base`.
pub fn is_broken_link_into(link: &Path, base: &Path) -> bool {
    let Ok(target) = std::fs::read_link(link) else {
        return false;
    };
    if link.exists() {
        return false; // target exists: not broken
    }
    let resolved = if target.is_absolute() {
        normalize(&target)
    } else {
        let parent = link.parent().unwrap_or_else(|| Path::new("/"));
        normalize(&parent.join(&target))
    };
    resolved.starts_with(base)
}

/// Build the plan for `config` against `base_dir`.
pub fn build_plan(config: &Config, base_dir: &Path) -> Plan {
    let base = normalize(base_dir);
    let mut steps = Vec::new();
    for task in &config.tasks {
        match task {
            Task::Create { dirs } => {
                for dir in dirs {
                    let path = resolve_dest(dir);
                    steps.push(PlanStep::CreateDir {
                        already_exists: path.is_dir(),
                        path: path.display().to_string(),
                    });
                }
            }
            Task::Clean { dirs } => {
                for dir in dirs {
                    let path = resolve_dest(dir);
                    let broken = find_broken_links(&path, &base)
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect();
                    steps.push(PlanStep::CleanDir {
                        dir: path.display().to_string(),
                        broken_links: broken,
                    });
                }
            }
            Task::Link { entries } => {
                for entry in entries {
                    steps.push(plan_link(entry, &base));
                }
            }
            Task::Shell { entries } => {
                for entry in entries {
                    steps.push(PlanStep::Shell {
                        command: entry.command.clone(),
                        description: entry.description.clone(),
                        gated: true,
                    });
                }
            }
        }
    }
    Plan {
        base_dir: base.display().to_string(),
        steps,
    }
}

fn plan_link(entry: &crate::model::LinkSpec, base: &Path) -> PlanStep {
    let dest_path = resolve_dest(&entry.dest);
    let dest = dest_path.display().to_string();
    let Some(source_rel) = &entry.source else {
        return PlanStep::Link {
            dest,
            source: None,
            create_parents: false,
            relative: false,
            action: LinkAction::SkipNull,
        };
    };
    let source_path = if Path::new(source_rel).is_absolute() {
        normalize(Path::new(source_rel))
    } else {
        normalize(&base.join(source_rel))
    };
    let source = source_path.display().to_string();
    let action = link_action(entry, &dest_path, &source_path, base);
    PlanStep::Link {
        dest,
        source: Some(source),
        create_parents: entry.create,
        relative: entry.relative,
        action,
    }
}

fn link_action(
    entry: &crate::model::LinkSpec,
    dest: &Path,
    source: &Path,
    base: &Path,
) -> LinkAction {
    if !source.starts_with(base) {
        return LinkAction::Blocked {
            reason: format!("source {} escapes the base directory", source.display()),
        };
    }
    if !source.exists() {
        return LinkAction::Blocked {
            reason: format!("source {} does not exist", source.display()),
        };
    }
    let Ok(metadata) = std::fs::symlink_metadata(dest) else {
        // Destination absent. The parent must exist or the
        // entry must allow creating it.
        let parent_ok = dest.parent().map(|p| p.is_dir()).unwrap_or(false);
        if parent_ok || entry.create {
            return LinkAction::Create;
        }
        return LinkAction::Blocked {
            reason: format!(
                "destination parent {} does not exist and create is not set",
                dest.parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ),
        };
    };
    if metadata.file_type().is_symlink() {
        let current = std::fs::read_link(dest)
            .map(|t| t.display().to_string())
            .unwrap_or_default();
        let current_abs = std::fs::read_link(dest)
            .map(|t| {
                if t.is_absolute() {
                    normalize(&t)
                } else {
                    normalize(&dest.parent().unwrap_or_else(|| Path::new("/")).join(&t))
                }
            })
            .unwrap_or_default();
        if current_abs == source {
            return LinkAction::AlreadyLinked;
        }
        if entry.relink {
            return LinkAction::Relink {
                current_target: current,
            };
        }
        return LinkAction::Blocked {
            reason: format!("destination is a symlink to {current} and relink is not set"),
        };
    }
    if entry.force {
        return LinkAction::Replace;
    }
    LinkAction::Blocked {
        reason: "destination exists and is not a symlink; force is not set".to_string(),
    }
}

/// The relative path from directory `from_dir` to `target`,
/// computed lexically. Used for `relative: true` links.
pub fn relative_target(from_dir: &Path, target: &Path) -> PathBuf {
    let from: Vec<String> = normalize(from_dir)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let to: Vec<String> = normalize(target)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let mut common = 0;
    while common < from.len() && common < to.len() && from[common] == to[common] {
        common += 1;
    }
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for part in &to[common..] {
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}
