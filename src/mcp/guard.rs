//! The era guard: qonfig's stdio front door.
//!
//! The modern MCP era (2026-07-28) opens a session with
//! `server/discover` and carries protocol negotiation in
//! per-request `_meta`; there is no `initialize`
//! handshake. Any `initialize` frame is therefore legacy
//! contact, whatever version string it carries, and is
//! answered here — the SDK never sees it — with the
//! designed `-32022` unsupported-version refusal naming
//! 2026-07-28 as the one supported version. Notifications
//! are dropped silently. `server/discover`, `ping`, and
//! `tools/list` forward to the SDK service (params
//! normalized to an object, so the typed envelope always
//! parses); `resources/list` forwards the same way, and
//! `resources/read` is shape-checked here (a string `uri`
//! must be present) so a malformed read refuses with the
//! exact `-32602` message; `tools/call` is shape-checked here so a
//! malformed call refuses with the exact `-32602` message
//! instead of dying inside the SDK's typed parser. The
//! SDK handler additionally pins its supported versions
//! to 2026-07-28, so era enforcement also lives at the
//! message level for anything the guard forwards.
//!
//! `classify` is pure and unit-tested without transport.
//! (Fleet pattern of record, after spina/wannier.)

use serde_json::{Map, Value, json};

pub const MODERN_VERSION: &str = "2026-07-28";

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const UNSUPPORTED_PROTOCOL_VERSION: i32 = -32022;

/// What the guard does with one inbound line.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// Forward this (possibly params-normalized) frame to the SDK.
    Forward(Value),
    /// Answer it here; the SDK never sees it.
    Respond(Value),
    /// Drop silently (blank line, notification).
    Drop,
}

fn error_frame(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The designed refusal of legacy-era contact: the
/// requested version echoed, the supported set named.
fn unsupported_version_frame(id: Value, requested: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": UNSUPPORTED_PROTOCOL_VERSION,
            "message": "Unsupported protocol version",
            "data": {"requested": requested, "supported": [MODERN_VERSION]}
        }
    })
}

/// Classify one inbound line.
pub fn classify(line: &[u8]) -> Action {
    let text = String::from_utf8_lossy(line);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Action::Drop;
    }
    let value: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(_) => {
            return Action::Respond(error_frame(Value::Null, PARSE_ERROR, "parse error"));
        }
    };
    let Some(object) = value.as_object() else {
        return Action::Respond(error_frame(
            Value::Null,
            INVALID_REQUEST,
            "request must be a JSON object",
        ));
    };
    // No `id` key: a notification. The modern era needs
    // none of them here; all are acknowledged silently.
    if !object.contains_key("id") {
        return Action::Drop;
    }
    let id = object.get("id").cloned().unwrap_or(Value::Null);
    let method = object.get("method").and_then(Value::as_str).unwrap_or("");
    match method {
        "initialize" => {
            let requested = object
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .map_or(Value::Null, |v| Value::String(v.to_string()));
            Action::Respond(unsupported_version_frame(id, requested))
        }
        "server/discover" | "ping" | "tools/list" | "resources/list" => {
            Action::Forward(normalize_params(value))
        }
        "resources/read" => match validate_read(object) {
            Ok(()) => Action::Forward(value),
            Err(message) => Action::Respond(error_frame(id, INVALID_PARAMS, &message)),
        },
        "tools/call" => match validate_call(object) {
            Ok(()) => Action::Forward(value),
            Err(message) => Action::Respond(error_frame(id, INVALID_PARAMS, &message)),
        },
        _ => Action::Respond(error_frame(id, METHOD_NOT_FOUND, "method not found")),
    }
}

/// A missing or non-object `params` is normalized to `{}`
/// so the SDK's typed envelope always parses.
fn normalize_params(mut value: Value) -> Value {
    let object = value.as_object_mut().expect("classified object");
    match object.get("params") {
        Some(p) if p.is_object() => {}
        _ => {
            object.insert("params".to_string(), json!({}));
        }
    }
    value
}

/// Shape-check a `resources/read` frame: params must carry
/// a non-empty string `uri`, or the read is refused here
/// with the baseline `-32602` instead of dying inside the
/// SDK's typed parser. A well-shaped read forwards
/// untouched; the handler owns the unknown-URI refusal.
fn validate_read(object: &Map<String, Value>) -> Result<(), String> {
    let Some(params) = object.get("params").and_then(Value::as_object) else {
        return Err("resources/read requires a uri".to_string());
    };
    match params.get("uri") {
        Some(Value::String(uri)) if !uri.is_empty() => Ok(()),
        _ => Err("resources/read requires a uri".to_string()),
    }
}

/// Shape-check a `tools/call` frame: a tool name must be
/// present as a string and arguments, when present, an
/// object. Anything else is a `-32602` here, not an SDK
/// parser death.
fn validate_call(object: &Map<String, Value>) -> Result<(), String> {
    let Some(params) = object.get("params").and_then(Value::as_object) else {
        return Err("tools/call requires an object `params`".to_string());
    };
    match params.get("name") {
        Some(Value::String(name)) if !name.is_empty() => {}
        _ => return Err("tools/call requires a string `name`".to_string()),
    }
    match params.get("arguments") {
        None | Some(Value::Null) => Ok(()),
        Some(Value::Object(_)) => Ok(()),
        Some(_) => Err("tools/call `arguments` must be an object".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_initialize_is_refused_with_supported_set() {
        let line = br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#;
        match classify(line) {
            Action::Respond(frame) => {
                assert_eq!(frame["error"]["code"], json!(UNSUPPORTED_PROTOCOL_VERSION));
                assert_eq!(frame["error"]["data"]["supported"], json!([MODERN_VERSION]));
                assert_eq!(frame["error"]["data"]["requested"], json!("2025-03-26"));
            }
            other => panic!("expected Respond, got {other:?}"),
        }
    }

    #[test]
    fn malformed_json_is_a_parse_error() {
        match classify(b"{not json") {
            Action::Respond(frame) => {
                assert_eq!(frame["error"]["code"], json!(PARSE_ERROR));
            }
            other => panic!("expected Respond, got {other:?}"),
        }
    }

    #[test]
    fn notifications_and_blanks_drop() {
        assert_eq!(classify(b""), Action::Drop);
        assert_eq!(
            classify(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            Action::Drop
        );
    }

    #[test]
    fn unknown_method_is_method_not_found() {
        match classify(br#"{"jsonrpc":"2.0","id":9,"method":"prompts/list"}"#) {
            Action::Respond(frame) => {
                assert_eq!(frame["error"]["code"], json!(METHOD_NOT_FOUND));
            }
            other => panic!("expected Respond, got {other:?}"),
        }
    }

    #[test]
    fn discover_forwards_with_normalized_params() {
        match classify(br#"{"jsonrpc":"2.0","id":2,"method":"server/discover"}"#) {
            Action::Forward(frame) => {
                assert_eq!(frame["params"], json!({}));
            }
            other => panic!("expected Forward, got {other:?}"),
        }
    }

    #[test]
    fn resources_list_forwards_with_normalized_params() {
        match classify(br#"{"jsonrpc":"2.0","id":7,"method":"resources/list"}"#) {
            Action::Forward(frame) => {
                assert_eq!(frame["params"], json!({}));
            }
            other => panic!("expected Forward, got {other:?}"),
        }
    }

    #[test]
    fn well_shaped_read_forwards_untouched() {
        let line =
            br#"{"jsonrpc":"2.0","id":8,"method":"resources/read","params":{"uri":"ui://qonfig/config-plan"}}"#;
        match classify(line) {
            Action::Forward(frame) => {
                assert_eq!(frame["params"]["uri"], json!("ui://qonfig/config-plan"));
            }
            other => panic!("expected Forward, got {other:?}"),
        }
    }

    #[test]
    fn uri_less_reads_are_invalid_params_here() {
        for line in [
            br#"{"jsonrpc":"2.0","id":1,"method":"resources/read","params":{}}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":1,"method":"resources/read"}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":1,"method":"resources/read","params":{"uri":7}}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":1,"method":"resources/read","params":{"uri":""}}"#.as_slice(),
        ] {
            match classify(line) {
                Action::Respond(frame) => {
                    assert_eq!(frame["error"]["code"], json!(INVALID_PARAMS));
                    assert_eq!(
                        frame["error"]["message"],
                        json!("resources/read requires a uri")
                    );
                }
                other => panic!("expected Respond, got {other:?}"),
            }
        }
    }

    #[test]
    fn malformed_call_is_invalid_params_here() {
        match classify(
            br#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"arguments":{}}}"#,
        ) {
            Action::Respond(frame) => {
                assert_eq!(frame["error"]["code"], json!(INVALID_PARAMS));
            }
            other => panic!("expected Respond, got {other:?}"),
        }
    }
}
