//! The unified task model: what every qonfig config file
//! means, independent of whether it was written as YAML,
//! JSON, or JSONC.
//!
//! A config is a list of task objects, each keyed by exactly
//! one directive: `defaults`, `clean`, `create`, `link`,
//! `shell`. A `defaults` task replaces the running defaults
//! for the directives it names (replaced, never merged —
//! the Python semantics); later tasks decode against the
//! defaults in force at their position.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use crate::error::{QfgError, QfgResult};

/// Hard caps: configs are small hand-written files; anything
/// past these bounds is refused, not wrestled with.
pub const TASKS_MAX: usize = 4096;
pub const ENTRIES_PER_DIRECTIVE_MAX: usize = 4096;

const DIRECTIVES: [&str; 5] = ["defaults", "clean", "create", "link", "shell"];

/// One effective link entry, defaults already applied.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinkSpec {
    /// Destination path (the map key): where the link lives.
    pub dest: String,
    /// Source path relative to the base directory; `None`
    /// is the format's explicit null — the entry is skipped.
    pub source: Option<String>,
    pub force: bool,
    pub relink: bool,
    pub create: bool,
    pub relative: bool,
}

/// One effective shell entry, defaults already applied.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShellSpec {
    pub command: String,
    pub description: Option<String>,
    pub stdin: Option<bool>,
    pub stdout: Option<bool>,
    pub stderr: Option<bool>,
}

/// One decoded task.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "directive", rename_all = "lowercase")]
pub enum Task {
    Clean { dirs: Vec<String> },
    Create { dirs: Vec<String> },
    Link { entries: Vec<LinkSpec> },
    Shell { entries: Vec<ShellSpec> },
}

/// A whole decoded config, in file order. `defaults` tasks
/// are consumed during decoding and do not appear here.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Config {
    pub tasks: Vec<Task>,
}

impl Config {
    /// Count tasks per directive name, for summaries.
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for task in &self.tasks {
            let name = match task {
                Task::Clean { .. } => "clean",
                Task::Create { .. } => "create",
                Task::Link { .. } => "link",
                Task::Shell { .. } => "shell",
            };
            *counts.entry(name).or_insert(0) += 1;
        }
        counts
    }
}

/// Decode a parsed JSON value into the model.
///
/// Contract: `value` must be an array of single-key objects
/// whose key is a known directive. Anything else is
/// QFG-PARSE (bad shape) or QFG-VALIDATE (right shape,
/// impossible content, e.g. a duplicate link destination).
pub fn decode(value: &Value) -> QfgResult<Config> {
    let items = value
        .as_array()
        .ok_or_else(|| QfgError::parse("config root must be a list of task objects"))?;
    if items.len() > TASKS_MAX {
        return Err(QfgError::new(
            crate::error::code::TOO_LARGE,
            format!("task count {} exceeds cap {TASKS_MAX}", items.len()),
        ));
    }
    let mut defaults: BTreeMap<String, Value> = BTreeMap::new();
    let mut tasks = Vec::new();
    let mut seen_dests: BTreeMap<String, usize> = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        let obj = item.as_object().ok_or_else(|| {
            QfgError::parse(format!("task {index} must be an object keyed by directive"))
        })?;
        if obj.len() != 1 {
            return Err(QfgError::parse(format!(
                "task {index} must carry exactly one directive, found {}",
                obj.len()
            )));
        }
        let (directive, body) = obj.iter().next().expect("one entry checked above");
        if !DIRECTIVES.contains(&directive.as_str()) {
            return Err(QfgError::parse(format!(
                "task {index}: unknown directive {directive:?}"
            )));
        }
        match directive.as_str() {
            "defaults" => apply_defaults(&mut defaults, body, index)?,
            "clean" => tasks.push(Task::Clean {
                dirs: decode_dir_list(body, "clean", index)?,
            }),
            "create" => tasks.push(Task::Create {
                dirs: decode_dir_list(body, "create", index)?,
            }),
            "link" => {
                let entries = decode_links(body, defaults.get("link"), index)?;
                for entry in &entries {
                    if let Some(first) = seen_dests.insert(entry.dest.clone(), index) {
                        return Err(QfgError::validate(format!(
                            "duplicate link destination {:?} (tasks {first} and {index})",
                            entry.dest
                        )));
                    }
                }
                tasks.push(Task::Link { entries });
            }
            "shell" => tasks.push(Task::Shell {
                entries: decode_shells(body, defaults.get("shell"), index)?,
            }),
            _ => unreachable!("directive checked against DIRECTIVES"),
        }
    }
    Ok(Config { tasks })
}

/// A `defaults` task replaces the defaults object for each
/// directive it names; other directives keep theirs.
fn apply_defaults(
    defaults: &mut BTreeMap<String, Value>,
    body: &Value,
    index: usize,
) -> QfgResult<()> {
    let obj = body
        .as_object()
        .ok_or_else(|| QfgError::parse(format!("task {index}: defaults must be an object")))?;
    for (directive, spec) in obj {
        if !DIRECTIVES.contains(&directive.as_str()) || directive == "defaults" {
            return Err(QfgError::parse(format!(
                "task {index}: defaults names unknown directive {directive:?}"
            )));
        }
        if !spec.is_object() {
            return Err(QfgError::parse(format!(
                "task {index}: defaults for {directive} must be an object"
            )));
        }
        defaults.insert(directive.clone(), spec.clone());
    }
    Ok(())
}

fn decode_dir_list(body: &Value, directive: &str, index: usize) -> QfgResult<Vec<String>> {
    let list = body.as_array().ok_or_else(|| {
        QfgError::parse(format!("task {index}: {directive} must be a list of paths"))
    })?;
    if list.len() > ENTRIES_PER_DIRECTIVE_MAX {
        return Err(QfgError::new(
            crate::error::code::TOO_LARGE,
            format!("task {index}: {directive} entries exceed cap"),
        ));
    }
    let mut dirs = Vec::with_capacity(list.len());
    for entry in list {
        let dir = entry.as_str().ok_or_else(|| {
            QfgError::parse(format!("task {index}: {directive} entries must be strings"))
        })?;
        dirs.push(dir.to_string());
    }
    Ok(dirs)
}

/// Read one boolean option from an entry object, falling
/// back to the directive defaults, then to `false`.
fn bool_option(
    entry: &serde_json::Map<String, Value>,
    defaults: Option<&Value>,
    key: &str,
) -> bool {
    if let Some(v) = entry.get(key) {
        return v.as_bool().unwrap_or(false);
    }
    if let Some(d) = defaults.and_then(|d| d.get(key)) {
        return d.as_bool().unwrap_or(false);
    }
    false
}

fn decode_links(body: &Value, defaults: Option<&Value>, index: usize) -> QfgResult<Vec<LinkSpec>> {
    let obj = body.as_object().ok_or_else(|| {
        QfgError::parse(format!(
            "task {index}: link must be an object mapping destination to source"
        ))
    })?;
    if obj.len() > ENTRIES_PER_DIRECTIVE_MAX {
        return Err(QfgError::new(
            crate::error::code::TOO_LARGE,
            format!("task {index}: link entries exceed cap"),
        ));
    }
    let mut entries = Vec::with_capacity(obj.len());
    for (dest, spec) in obj {
        let entry = decode_link_entry(dest, spec, defaults, index)?;
        entries.push(entry);
    }
    Ok(entries)
}

fn decode_link_entry(
    dest: &str,
    spec: &Value,
    defaults: Option<&Value>,
    index: usize,
) -> QfgResult<LinkSpec> {
    match spec {
        Value::Null => Ok(LinkSpec {
            dest: dest.to_string(),
            source: None,
            force: false,
            relink: false,
            create: false,
            relative: false,
        }),
        Value::String(source) => Ok(LinkSpec {
            dest: dest.to_string(),
            source: Some(source.clone()),
            force: bool_option(&serde_json::Map::new(), defaults, "force"),
            relink: bool_option(&serde_json::Map::new(), defaults, "relink"),
            create: bool_option(&serde_json::Map::new(), defaults, "create"),
            relative: bool_option(&serde_json::Map::new(), defaults, "relative"),
        }),
        Value::Object(fields) => {
            let source = match fields.get("path") {
                Some(Value::String(p)) => Some(p.clone()),
                Some(Value::Null) | None => None,
                Some(_) => {
                    return Err(QfgError::parse(format!(
                        "task {index}: link {dest:?} path must be a string"
                    )));
                }
            };
            Ok(LinkSpec {
                dest: dest.to_string(),
                source,
                force: bool_option(fields, defaults, "force"),
                relink: bool_option(fields, defaults, "relink"),
                create: bool_option(fields, defaults, "create"),
                relative: bool_option(fields, defaults, "relative"),
            })
        }
        _ => Err(QfgError::parse(format!(
            "task {index}: link {dest:?} must be a string, null, or an object"
        ))),
    }
}

fn decode_shells(
    body: &Value,
    defaults: Option<&Value>,
    index: usize,
) -> QfgResult<Vec<ShellSpec>> {
    let list = body
        .as_array()
        .ok_or_else(|| QfgError::parse(format!("task {index}: shell must be a list")))?;
    if list.len() > ENTRIES_PER_DIRECTIVE_MAX {
        return Err(QfgError::new(
            crate::error::code::TOO_LARGE,
            format!("task {index}: shell entries exceed cap"),
        ));
    }
    let mut entries = Vec::with_capacity(list.len());
    for item in list {
        entries.push(decode_shell_entry(item, defaults, index)?);
    }
    Ok(entries)
}

fn opt_bool(
    fields: &serde_json::Map<String, Value>,
    defaults: Option<&Value>,
    key: &str,
) -> Option<bool> {
    if let Some(v) = fields.get(key) {
        return v.as_bool();
    }
    defaults.and_then(|d| d.get(key)).and_then(Value::as_bool)
}

fn decode_shell_entry(
    item: &Value,
    defaults: Option<&Value>,
    index: usize,
) -> QfgResult<ShellSpec> {
    match item {
        Value::String(command) => {
            if command.trim().is_empty() {
                return Err(QfgError::validate(format!(
                    "task {index}: shell command must not be empty"
                )));
            }
            Ok(ShellSpec {
                command: command.clone(),
                description: None,
                stdin: opt_bool(&serde_json::Map::new(), defaults, "stdin"),
                stdout: opt_bool(&serde_json::Map::new(), defaults, "stdout"),
                stderr: opt_bool(&serde_json::Map::new(), defaults, "stderr"),
            })
        }
        Value::Array(pair) => {
            if pair.len() != 2 {
                return Err(QfgError::parse(format!(
                    "task {index}: shell pair form must be [command, description]"
                )));
            }
            let command = pair[0].as_str().ok_or_else(|| {
                QfgError::parse(format!("task {index}: shell command must be a string"))
            })?;
            if command.trim().is_empty() {
                return Err(QfgError::validate(format!(
                    "task {index}: shell command must not be empty"
                )));
            }
            let description = pair[1].as_str().map(str::to_string);
            Ok(ShellSpec {
                command: command.to_string(),
                description,
                stdin: None,
                stdout: None,
                stderr: None,
            })
        }
        Value::Object(fields) => {
            let command = fields
                .get("command")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    QfgError::parse(format!(
                        "task {index}: shell object form requires a string command"
                    ))
                })?;
            if command.trim().is_empty() {
                return Err(QfgError::validate(format!(
                    "task {index}: shell command must not be empty"
                )));
            }
            Ok(ShellSpec {
                command: command.to_string(),
                description: fields
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                stdin: opt_bool(fields, defaults, "stdin"),
                stdout: opt_bool(fields, defaults, "stdout"),
                stderr: opt_bool(fields, defaults, "stderr"),
            })
        }
        _ => Err(QfgError::parse(format!(
            "task {index}: shell entries must be strings, pairs, or objects"
        ))),
    }
}
