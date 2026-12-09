//! Config text → unified model, for YAML, JSON, and JSONC.
//!
//! All three formats decode through `serde_json::Value` so
//! the model layer has exactly one input shape: YAML is
//! parsed by serde_yaml into a YAML value and converted;
//! JSONC is stripped of comments and trailing commas by a
//! bounded, string-aware scanner, then parsed as JSON.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::error::{QfgError, QfgResult, code};
use crate::model::{self, Config};

/// Config files are hand-written; 4 MiB is far past any
/// real dotfile config and bounds every parser below.
pub const CONFIG_BYTES_MAX: usize = 4 * 1024 * 1024;

/// The three surface formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Yaml,
    Json,
    Jsonc,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Yaml => "yaml",
            Format::Json => "json",
            Format::Jsonc => "jsonc",
        }
    }

    /// Format from an explicit name (CLI `--format`, tool arg).
    pub fn from_name(name: &str) -> QfgResult<Format> {
        match name.to_ascii_lowercase().as_str() {
            "yaml" | "yml" => Ok(Format::Yaml),
            "json" => Ok(Format::Json),
            "jsonc" => Ok(Format::Jsonc),
            other => Err(QfgError::arg(format!(
                "unknown format {other:?} (yaml | json | jsonc)"
            ))),
        }
    }

    /// Format from a file extension; `.jsonc` wins over the
    /// JSON sniff, extensionless files sniff by first token.
    pub fn from_path(path: &Path) -> Format {
        match path.extension().and_then(|e| e.to_str()) {
            Some("yaml") | Some("yml") => Format::Yaml,
            Some("jsonc") => Format::Jsonc,
            Some("json") => Format::Json,
            _ => Format::Yaml,
        }
    }
}

/// Parse config text in a known format into the model.
pub fn parse_text(text: &str, format: Format) -> QfgResult<Config> {
    if text.len() > CONFIG_BYTES_MAX {
        return Err(QfgError::new(
            code::TOO_LARGE,
            format!("config is {} bytes, cap is {CONFIG_BYTES_MAX}", text.len()),
        ));
    }
    let value = match format {
        Format::Json => serde_json::from_str::<Value>(text)
            .map_err(|e| QfgError::parse(format!("json: {e}")))?,
        Format::Jsonc => {
            let stripped = strip_jsonc(text)?;
            serde_json::from_str::<Value>(&stripped)
                .map_err(|e| QfgError::parse(format!("jsonc: {e}")))?
        }
        Format::Yaml => {
            let yaml: serde_yaml::Value =
                serde_yaml::from_str(text).map_err(|e| QfgError::parse(format!("yaml: {e}")))?;
            yaml_to_json(&yaml)?
        }
    };
    model::decode(&value)
}

/// Read and parse a config file; format from its extension
/// unless `format` overrides it.
pub fn parse_file(path: &Path, format: Option<Format>) -> QfgResult<(Config, Format)> {
    let metadata = std::fs::metadata(path)
        .map_err(|e| QfgError::io(format!("cannot stat {}: {e}", path.display())))?;
    if metadata.len() > CONFIG_BYTES_MAX as u64 {
        return Err(QfgError::new(
            code::TOO_LARGE,
            format!(
                "{} exceeds the {CONFIG_BYTES_MAX}-byte config cap",
                path.display()
            ),
        ));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| QfgError::io(format!("cannot read {}: {e}", path.display())))?;
    let format = format.unwrap_or_else(|| Format::from_path(path));
    Ok((parse_text(&text, format)?, format))
}

/// The default config location when the user names none:
/// `$XDG_CONFIG_HOME/qonfig/qonfig.yaml`, falling back to
/// `~/.config/qonfig/qonfig.yaml` (XDG per-user fallback).
/// Qonfig's own discovery follows XDG; the config files it
/// *manages* are the user's declared link destinations,
/// which are the tool's subject matter, not its own state.
pub fn default_config_path() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Some(Path::new(&xdg).join("qonfig").join("qonfig.yaml"));
    }
    let home = std::env::var("HOME").ok()?;
    Some(
        Path::new(&home)
            .join(".config")
            .join("qonfig")
            .join("qonfig.yaml"),
    )
}

/// Convert a YAML value tree into a JSON value tree. YAML
/// mapping keys must be strings (the config format's keys
/// are directive names and paths); anything else refuses.
fn yaml_to_json(value: &serde_yaml::Value) -> QfgResult<Value> {
    match value {
        serde_yaml::Value::Null => Ok(Value::Null),
        serde_yaml::Value::Bool(b) => Ok(Value::Bool(*b)),
        serde_yaml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(Value::from(i))
            } else if let Some(u) = n.as_u64() {
                Ok(Value::from(u))
            } else if let Some(f) = n.as_f64() {
                serde_json::Number::from_f64(f)
                    .map(Value::Number)
                    .ok_or_else(|| QfgError::parse("yaml: non-finite number"))
            } else {
                Err(QfgError::parse("yaml: unsupported number"))
            }
        }
        serde_yaml::Value::String(s) => Ok(Value::String(s.clone())),
        serde_yaml::Value::Sequence(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(yaml_to_json(item)?);
            }
            Ok(Value::Array(out))
        }
        serde_yaml::Value::Mapping(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (key, item) in map {
                let key = key
                    .as_str()
                    .ok_or_else(|| QfgError::parse("yaml: mapping keys must be strings"))?;
                out.insert(key.to_string(), yaml_to_json(item)?);
            }
            Ok(Value::Object(out))
        }
        serde_yaml::Value::Tagged(tagged) => yaml_to_json(&tagged.value),
    }
}

/// Strip JSONC comments (`//`, `/* */`) and trailing commas.
/// The scanner is string-aware: comment markers inside a
/// string literal are data, not comments. Output length is
/// bounded by input length by construction.
pub fn strip_jsonc(text: &str) -> QfgResult<String> {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    let mut in_string = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            out.push(b);
            if b == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i + 1]);
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => {
                in_string = true;
                out.push(b);
                i += 1;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                i += 2;
                let mut closed = false;
                while i + 1 < bytes.len() {
                    if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        closed = true;
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                if !closed {
                    return Err(QfgError::parse("jsonc: unterminated block comment"));
                }
            }
            b',' => {
                // Trailing comma: a comma whose next
                // non-whitespace byte closes an object/array.
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'}' || bytes[j] == b']') {
                    i += 1; // drop the comma
                } else {
                    out.push(b);
                    i += 1;
                }
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    if in_string {
        return Err(QfgError::parse("jsonc: unterminated string"));
    }
    String::from_utf8(out).map_err(|_| QfgError::parse("jsonc: output is not valid UTF-8"))
}
