//! Derived artefacts: `server.json`, the agent card,
//! and the MCP server card — generated from the live
//! tool surface in `crate::dispatch`, never hand-kept
//! (repo standard §4, the derivation clause).
//!
//! The release gate diffs the committed card's tool list
//! against the release build's `tools/list`; the
//! `generatedFrom` stamp records the commit the
//! generator ran at.

use serde_json::{Value, json};

use crate::dispatch;

/// The `tools/list` payload, from the one source.
pub fn tools_list_json() -> Value {
    let tools: Vec<Value> = dispatch::tool_definitions()
        .into_iter()
        .map(|(name, description, input_schema)| {
            json!({
                "name": name,
                "description": description,
                "inputSchema": Value::Object(input_schema),
            })
        })
        .collect();
    json!({"tools": tools})
}

/// Today's date as YYYY-MM-DD, from the system clock
/// (civil-from-days; no date dependency for one stamp).
pub fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn generated_from() -> Value {
    let commit =
        std::env::var("QONFIG_SOURCE_COMMIT").unwrap_or_else(|_| "working-tree".to_string());
    json!({
        "sourceCommit": commit,
        "date": today(),
        "generator": "qonfig card (in-tree generator, from live tools/list)",
    })
}

/// The agent card (`.well-known/agent-card.json`).
/// Qonfig speaks A2A for real, so the card declares the
/// A2A interface alongside the MCP extension params.
pub fn agent_card() -> Value {
    json!({
        "name": "Qonfig",
        "description": "Dotfile manager (Rust port): parses qonfig configs (YAML, JSON, JSONC) of link / clean / create / shell tasks into one model, validates and plans them deterministically against a base directory, and applies them — shell entries refused unless explicitly enabled. This card is a discovery record and capability manifest; Qonfig speaks MCP over stdio (modern era only, 2026-07-28) and A2A over HTTP JSON-RPC, both over the same dispatch.",
        "provider": {"organization": "Qompass AI", "url": "https://qompass.ai"},
        "documentationUrl": "https://github.com/qompassai/Qonfig",
        "version": env!("CARGO_PKG_VERSION"),
        "defaultInputModes": ["application/json"],
        "defaultOutputModes": ["application/json"],
        "capabilities": {
            "streaming": false,
            "pushNotifications": false,
            "extensions": [{
                "uri": "https://qompass.ai/extensions/mcp-interface/v1",
                "description": "Qonfig's primary face is an MCP server over stdio (modern era only). The params carry the invocation facts a client-config generator needs to wire the server from the card alone. Qonfig also speaks A2A: the JSON-RPC interface in supportedInterfaces accepts message/send tasks whose data part names an MCP tool ({tool, arguments}); the same operations back both faces.",
                "required": false,
                "params": {
                    "generatedFrom": generated_from(),
                    "implementation": "mcp",
                    "interface": "mcp",
                    "invocation": {
                        "args": ["serve"],
                        "command": "qonfig",
                        "protocolEra": "2026-07-28",
                        "transport": "stdio"
                    },
                    "registryName": "ai.qompass/qonfig"
                }
            }]
        },
        "supportedInterfaces": [{
            "url": "http://127.0.0.1:8737/",
            "protocolBinding": "JSONRPC",
            "protocolVersion": "1.0"
        }],
        "skills": [
            {
                "id": "config-lifecycle",
                "name": "Config lifecycle",
                "description": "Parse, validate, plan, and apply qonfig dotfile configs (config_parse, config_validate, config_plan, config_apply). Planning is a pure dry run; apply refuses on blocked steps and never runs shell entries unless allow_shell is set.",
                "tags": ["dotfiles", "config", "symlink"],
                "tools": ["config_parse", "config_validate", "config_plan", "config_apply"]
            },
            {
                "id": "scene-and-selftest",
                "name": "Scene view and selftest",
                "description": "Render a config as a 3D graph in 24-bit colour (scene3d) and run the composed positive control (selftest).",
                "tags": ["3d", "tui", "verification"],
                "tools": ["scene3d", "selftest"]
            }
        ]
    })
}

/// The MCP server card (`.well-known/mcp/server-card.json`,
/// SEP-1649 shape as the estate carries it).
pub fn server_card() -> Value {
    let tools = tools_list_json()
        .get("tools")
        .cloned()
        .unwrap_or(Value::Array(vec![]));
    json!({
        "name": "Qonfig",
        "registryName": "ai.qompass/qonfig",
        "version": env!("CARGO_PKG_VERSION"),
        "protocolEra": "2026-07-28",
        "transport": "stdio",
        "generatedFrom": generated_from(),
        "tools": tools,
    })
}

/// The registry manifest (`server.json` at repo root).
pub fn server_json() -> Value {
    json!({
        "$schema": "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json",
        "name": "ai.qompass/qonfig",
        "title": "Qonfig",
        "description": "Qonfig: dotfile manager — parse, validate, plan, and apply link/clean/create/shell configs (YAML, JSON, JSONC), with MCP + A2A faces and a 3D TUI.",
        "version": env!("CARGO_PKG_VERSION"),
        "websiteUrl": "https://github.com/qompassai/Qonfig",
        "repository": {"source": "github", "url": "https://github.com/qompassai/Qonfig"},
        "packages": [{
            "registryType": "cargo",
            "identifier": "qonfig",
            "version": env!("CARGO_PKG_VERSION"),
            "transport": {"type": "stdio"}
        }],
        "_meta": {
            "io.modelcontextprotocol.registry/publisher-provided": {
                "ai.qompass/generated-from": generated_from(),
                "ai.qompass/identity": {
                    "github": "https://github.com/qompassai",
                    "publisher": "Qompass AI"
                }
            }
        }
    })
}
