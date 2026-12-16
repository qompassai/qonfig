//! Qonfig's OWN server configuration — the settings of the
//! serving faces, as opposed to the dotfile configs qonfig
//! *manages* (its subject matter, discovered separately by
//! [`crate::parse::default_config_path`]).
//!
//! The file is `$XDG_CONFIG_HOME/qonfig/qonfig.toml` (env-first;
//! fallback `~/.config/qonfig/qonfig.toml`). Today it carries one
//! setting: the A2A face's bind address. Precedence:
//! `--bind` flag > this file > the compiled-in default
//! (`127.0.0.1:8737`). A missing file is not an error; a file
//! that exists but does not parse is a hard error naming the
//! file, raised only when a face actually consumes the setting.

use std::path::PathBuf;

use serde::Deserialize;

use crate::error::{QfgError, QfgResult};

/// The compiled-in A2A bind, used when neither flag nor file
/// names one.
pub const DEFAULT_BIND: &str = "127.0.0.1:8737";

/// The settings the server config file may carry.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerConfig {
    /// A2A bind address default (the `--bind` default).
    pub bind: Option<String>,
}

/// The config home: `$XDG_CONFIG_HOME` when set non-empty, else
/// `$HOME/.config`. Pure for testability.
fn config_home(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    if let Some(xdg) = xdg {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg));
        }
    }
    home.map(|h| PathBuf::from(h).join(".config"))
}

/// The server config file: `<config home>/qonfig/qonfig.toml`.
pub fn server_config_path() -> Option<PathBuf> {
    config_home(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
    .map(|home| home.join("qonfig").join("qonfig.toml"))
}

/// Load the server config at `path`: missing file → defaults;
/// malformed file → an error naming the file.
pub fn load_from(path: &std::path::Path) -> QfgResult<ServerConfig> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ServerConfig::default());
        }
        Err(e) => {
            return Err(QfgError::io(format!(
                "read server config {}: {e}",
                path.display()
            )));
        }
    };
    toml::from_str(&text)
        .map_err(|e| QfgError::io(format!("parse server config {}: {e}", path.display())))
}

/// Load the server config from its XDG default location.
pub fn load() -> QfgResult<ServerConfig> {
    match server_config_path() {
        Some(path) => load_from(&path),
        None => Ok(ServerConfig::default()),
    }
}

/// Resolve the A2A bind: flag > config file > compiled-in default.
pub fn resolve_bind(flag: Option<&str>) -> QfgResult<String> {
    if let Some(bind) = flag {
        return Ok(bind.to_string());
    }
    Ok(load()?.bind.unwrap_or_else(|| DEFAULT_BIND.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn config_home_prefers_xdg_then_dot_config() {
        assert_eq!(
            config_home(
                Some(OsString::from("/cfg")),
                Some(OsString::from("/home/u"))
            ),
            Some(PathBuf::from("/cfg"))
        );
        assert_eq!(
            config_home(None, Some(OsString::from("/home/u"))),
            Some(PathBuf::from("/home/u/.config"))
        );
        assert_eq!(
            config_home(Some(OsString::new()), Some(OsString::from("/home/u"))),
            Some(PathBuf::from("/home/u/.config"))
        );
    }

    #[test]
    fn missing_file_is_defaults_not_error() {
        let dir = std::env::temp_dir().join(format!("qonfig-srv-{}", std::process::id()));
        let cfg = load_from(&dir.join("absent.toml")).unwrap();
        assert!(cfg.bind.is_none());
    }

    #[test]
    fn file_parses_and_broken_file_names_itself() {
        let dir = std::env::temp_dir().join(format!("qonfig-srv2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("qonfig.toml");
        std::fs::write(&path, "bind = \"127.0.0.1:9999\"\n").unwrap();
        assert_eq!(
            load_from(&path).unwrap().bind.as_deref(),
            Some("127.0.0.1:9999")
        );
        std::fs::write(&path, "bind = [nope\n").unwrap();
        let err = load_from(&path).unwrap_err();
        assert!(
            err.message.contains("qonfig.toml"),
            "error names the file: {}",
            err.message
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
