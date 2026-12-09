//! Apply: execute a plan.
//!
//! Discipline: validate → prepare → commit. If any link
//! step is Blocked, apply refuses before mutating anything
//! (QFG-APPLY) — a half-applied dotfile config is worse
//! than an unapplied one. Shell steps are refused unless
//! the caller explicitly enables them (`allow_shell`);
//! that refusal is the port's standing deviation from the
//! Python tool, which ran shell entries unconditionally.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::error::{QfgError, QfgResult, code};
use crate::plan::{self, LinkAction, Plan, PlanStep};

/// Shell steps get a hard deadline and bounded capture.
pub const SHELL_DEADLINE: Duration = Duration::from_secs(30);
pub const SHELL_OUTPUT_BYTES_MAX: usize = 64 * 1024;

/// The outcome of an apply.
#[derive(Debug, Default, Serialize)]
pub struct ApplyReport {
    /// Human-readable record of each mutation, in order.
    pub applied: Vec<String>,
    /// Shell steps not run because execution was not enabled.
    pub shell_refused: usize,
    /// Shell steps run to a zero exit.
    pub shell_ran: usize,
}

/// Execute `plan`. `base_dir` is used to re-verify clean
/// targets at commit time (a link listed as broken at plan
/// time is removed only if it is *still* a broken symlink
/// into the base when its turn comes).
pub fn apply_plan(plan: &Plan, base_dir: &Path, allow_shell: bool) -> QfgResult<ApplyReport> {
    let blocked = plan.blocked_count();
    if blocked > 0 {
        return Err(QfgError::new(
            code::APPLY,
            format!("plan contains {blocked} blocked link step(s); refusing before mutating"),
        ));
    }
    let mut report = ApplyReport::default();
    for step in &plan.steps {
        match step {
            PlanStep::CreateDir { path, .. } => {
                std::fs::create_dir_all(path)?;
                report.applied.push(format!("create dir {path}"));
            }
            PlanStep::CleanDir { broken_links, .. } => {
                for link in broken_links {
                    let path = PathBuf::from(link);
                    if plan::is_broken_link_into(&path, base_dir) {
                        std::fs::remove_file(&path)?;
                        report.applied.push(format!("clean broken link {link}"));
                    }
                }
            }
            PlanStep::Link {
                dest,
                source,
                create_parents,
                relative,
                action,
            } => {
                apply_link(
                    dest,
                    source,
                    *create_parents,
                    *relative,
                    action,
                    &mut report,
                )?;
            }
            PlanStep::Shell { command, .. } => {
                if allow_shell {
                    run_shell(command)?;
                    report.shell_ran += 1;
                    report.applied.push(format!("shell {command}"));
                } else {
                    report.shell_refused += 1;
                }
            }
        }
    }
    Ok(report)
}

fn apply_link(
    dest: &str,
    source: &Option<String>,
    create_parents: bool,
    relative: bool,
    action: &LinkAction,
    report: &mut ApplyReport,
) -> QfgResult<()> {
    let Some(source) = source else {
        return Ok(()); // SkipNull: nothing to do
    };
    let dest_path = PathBuf::from(dest);
    let source_path = PathBuf::from(source);
    match action {
        LinkAction::SkipNull | LinkAction::AlreadyLinked => Ok(()),
        LinkAction::Blocked { reason } => Err(QfgError::new(
            code::APPLY,
            format!("blocked step reached apply: {reason}"),
        )),
        LinkAction::Create | LinkAction::Relink { .. } | LinkAction::Replace => {
            if matches!(action, LinkAction::Relink { .. }) {
                std::fs::remove_file(&dest_path)?;
            }
            if matches!(action, LinkAction::Replace) {
                remove_any(&dest_path)?;
            }
            if create_parents && let Some(parent) = dest_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let target = if relative {
                let parent = dest_path.parent().unwrap_or_else(|| Path::new("/"));
                plan::relative_target(parent, &source_path)
            } else {
                source_path.clone()
            };
            make_symlink(&target, &dest_path)?;
            report
                .applied
                .push(format!("link {dest} -> {}", target.display()));
            Ok(())
        }
    }
}

/// Remove a file, symlink, or directory tree at `path`
/// (the `force` case). The path came from the user's own
/// config; the plan already disclosed this step.
fn remove_any(path: &Path) -> QfgResult<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.is_dir() && !metadata.file_type().is_symlink() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(unix)]
fn make_symlink(target: &Path, dest: &Path) -> QfgResult<()> {
    std::os::unix::fs::symlink(target, dest)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_symlink(_target: &Path, _dest: &Path) -> QfgResult<()> {
    Err(QfgError::new(
        code::APPLY,
        "symlink creation is not supported on this platform",
    ))
}

/// Run one shell entry through `$SHELL -c`, with a hard
/// deadline and bounded output capture. The command text
/// is the config format's own contract (the user's config
/// names its own commands); it is never built from qonfig
/// inputs beyond the entry itself.
fn run_shell(command: &str) -> QfgResult<()> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
    let mut child = Command::new(&shell)
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| QfgError::io(format!("cannot spawn {shell}: {e}")))?;
    let deadline = Instant::now() + SHELL_DEADLINE;
    loop {
        match child.try_wait()? {
            Some(status) => {
                // Drain what is left, bounded; the verdict
                // is the exit status, not the output.
                if let Some(mut out) = child.stdout.take() {
                    let mut sink = Vec::new();
                    let _ = out
                        .by_ref()
                        .take(SHELL_OUTPUT_BYTES_MAX as u64)
                        .read_to_end(&mut sink);
                }
                if status.success() {
                    return Ok(());
                }
                return Err(QfgError::new(
                    code::APPLY,
                    format!("shell step exited with {status}: {command}"),
                ));
            }
            None => {
                if Instant::now() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(QfgError::new(
                        code::APPLY,
                        format!("shell step exceeded the 30s deadline: {command}"),
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
