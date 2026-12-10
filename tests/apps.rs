//! The MCP Apps surface's protocol proof (SEP-1865).
//!
//! A scripted client drives the real binary over stdio through
//! two sessions against a fixture config:
//! - Session A declares `io.modelcontextprotocol/ui` in its
//!   client capabilities: discover must advertise the extension
//!   back, the config plan must be listable and readable as a
//!   `ui://` resource with the Apps MIME type, rendered from
//!   the fixture config's live plan, and `config_plan` must
//!   carry the `_meta.ui.resourceUri` link on its definition.
//! - Session B withholds the extension: `config_plan` must
//!   still return the complete result as ordinary text,
//!   byte-identical to session A's — the App is an
//!   enhancement, never the only path.
//!
//! Plus adversarial reads: an unknown `ui://` URI is a typed
//! refusal, a URI-less read is refused at the era guard, and a
//! markup-carrying link destination cannot break out of the
//! page's embedded data block. (The synthetic-payload case is
//! a unit test in src/mcp/app.rs.)

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use rmcp::ServerHandler;
use serde_json::{Value, json};

use qonfig::mcp::app;
use qonfig::mcp::server::QonfigServer;

const PV: &str = "2026-07-28";

/// The fixture: a home (the plan base) holding one source file,
/// an XDG config home holding the default config, and a link
/// destination whose name is a markup payload.
struct Fixture {
    root: PathBuf,
    home: PathBuf,
    config_path: PathBuf,
}

fn fixture(tag: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("qonfig-apps-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("home");
    let xdg = root.join("xdg");
    std::fs::create_dir_all(home.join("cfg")).unwrap();
    std::fs::create_dir_all(xdg.join("qonfig")).unwrap();
    std::fs::write(home.join("cfg/app.conf"), "key = value\n").unwrap();
    let dest = format!(
        "{}/evil</script><script>alert(1)</script>.conf",
        home.display()
    );
    let yaml = format!("- link:\n    \"{dest}\":\n      path: cfg/app.conf\n      create: true\n");
    let config_path = xdg.join("qonfig").join("qonfig.yaml");
    std::fs::write(&config_path, yaml).unwrap();
    // The serve child resolves the default config through its
    // own environment; keep the paths for the spawn + calls.
    Fixture {
        root,
        home,
        config_path,
    }
}

fn meta(client_capabilities: Value) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": PV,
        "io.modelcontextprotocol/clientInfo": {"name": "qonfig-apps-test", "version": "1.0"},
        "io.modelcontextprotocol/clientCapabilities": client_capabilities
    })
}

fn ui_caps() -> Value {
    json!({"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}})
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
    next_id: i64,
}

impl Client {
    fn spawn(fx: &Fixture) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qonfig"))
            .arg("serve")
            .env("HOME", &fx.home)
            .env("XDG_CONFIG_HOME", fx.root.join("xdg").to_str().unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn qonfig serve");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Client {
            child,
            stdin,
            rx,
            next_id: 0,
        }
    }

    fn request(&mut self, method: &str, params: Value, caps: &Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let mut params = params;
        params
            .as_object_mut()
            .unwrap()
            .insert("_meta".to_string(), meta(caps.clone()));
        let frame = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut line = serde_json::to_string(&frame).unwrap();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
        loop {
            let line = self
                .rx
                .recv_timeout(Duration::from_secs(30))
                .unwrap_or_else(|_| panic!("no response to {method} within 30s"));
            let frame: Value = serde_json::from_str(&line).expect("response is JSON");
            if frame["id"] == json!(id) {
                return frame;
            }
        }
    }

    fn discover(&mut self, caps: &Value) -> Value {
        let frame = self.request("server/discover", json!({}), caps);
        assert!(frame.get("result").is_some(), "discover failed: {frame}");
        frame["result"].clone()
    }

    fn plan_text(&mut self, fx: &Fixture, caps: &Value) -> String {
        let frame = self.request(
            "tools/call",
            json!({"name": "config_plan", "arguments": {
                "path": fx.config_path.to_str().unwrap(),
                "base_dir": fx.home.to_str().unwrap(),
            }}),
            caps,
        );
        let result = frame
            .get("result")
            .unwrap_or_else(|| panic!("no result: {frame}"));
        assert_ne!(
            result.get("isError").and_then(Value::as_bool),
            Some(true),
            "config_plan errored: {frame}"
        );
        result["content"][0]["text"]
            .as_str()
            .expect("text content")
            .to_string()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

// ---------- validation half ----------

#[test]
fn capabilities_advertise_the_apps_extension() {
    let server = QonfigServer::new();
    let info = server.get_info();
    let caps = &info.capabilities;
    assert!(caps.tools.is_some(), "tools capability kept");
    assert!(caps.resources.is_some(), "resources capability added");
    let extensions = caps.extensions.as_ref().expect("extensions advertised");
    let ui = extensions
        .get(app::UI_EXTENSION_ID)
        .expect("Apps extension advertised");
    assert_eq!(ui["mimeTypes"], json!([app::APP_MIME_TYPE]));
}

#[test]
fn apps_session_negotiates_fetches_and_falls_back() {
    let fx = fixture("proto");
    let caps_a = ui_caps();

    // Session A — the client declares the Apps extension.
    let mut a = Client::spawn(&fx);
    let discovered = a.discover(&caps_a);
    let extensions = &discovered["capabilities"]["extensions"];
    assert_eq!(
        extensions["io.modelcontextprotocol/ui"]["mimeTypes"],
        json!(["text/html;profile=mcp-app"]),
        "discover advertises the Apps extension: {discovered}"
    );
    assert!(
        discovered["capabilities"]["resources"].is_object(),
        "resources capability advertised"
    );

    let frame = a.request("tools/list", json!({}), &caps_a);
    let tools = frame["result"]["tools"].as_array().expect("tools array");
    let plan_tool = tools
        .iter()
        .find(|t| t["name"] == "config_plan")
        .expect("config_plan served");
    assert_eq!(
        plan_tool["_meta"]["ui"]["resourceUri"],
        app::PLAN_URI,
        "the tool links its App resource"
    );

    let text_a = a.plan_text(&fx, &caps_a);
    assert!(
        text_a.contains("evil"),
        "config_plan returns the fixture plan: {text_a}"
    );

    let frame = a.request("resources/list", json!({}), &caps_a);
    let resources = frame["result"]["resources"]
        .as_array()
        .expect("resources array");
    assert_eq!(resources.len(), 1, "exactly the config-plan resource");
    let resource = &resources[0];
    assert_eq!(resource["uri"], app::PLAN_URI);
    assert_eq!(resource["mimeType"], app::APP_MIME_TYPE);
    assert_eq!(
        resource["_meta"]["ui"]["csp"]["connectDomains"],
        json!([]),
        "resource _meta.ui carries the no-external-origins CSP"
    );
    assert_eq!(
        resource["_meta"]["ui"]["permissions"],
        json!({}),
        "no host permissions requested"
    );

    let frame = a.request("resources/read", json!({"uri": app::PLAN_URI}), &caps_a);
    let contents = frame["result"]["contents"]
        .as_array()
        .expect("contents array");
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0]["mimeType"], app::APP_MIME_TYPE);
    let html = contents[0]["text"].as_str().expect("html text");
    assert!(html.contains("id=\"plan-data\""), "payload block present");
    assert!(
        html.contains("\\u003c/script>"),
        "the markup destination is escaped in the payload: {html}"
    );
    assert_eq!(
        html.matches("</script>").count(),
        2,
        "the payload cannot close the embedded block"
    );
    assert!(
        html.contains("\"blocked\":0"),
        "the live plan renders in the payload: {html}"
    );
    drop(a);

    // Session B — the client withholds the extension entirely.
    let mut b = Client::spawn(&fx);
    b.discover(&json!({}));
    let text_b = b.plan_text(&fx, &json!({}));
    assert_eq!(
        text_a, text_b,
        "the config_plan text is byte-identical with and without the extension"
    );
    drop(b);
    let _ = std::fs::remove_dir_all(&fx.root);
}

// ---------- adversarial half ----------

#[test]
fn unknown_resource_read_is_a_typed_refusal() {
    let fx = fixture("unknown");
    let mut s = Client::spawn(&fx);
    s.discover(&json!({}));
    let frame = s.request(
        "resources/read",
        json!({"uri": "ui://qonfig/nope"}),
        &json!({}),
    );
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "invalid params: {frame}");
    assert!(
        error["message"]
            .as_str()
            .unwrap_or("")
            .contains("unknown resource: ui://qonfig/nope"),
        "message names the refused URI: {frame}"
    );
    drop(s);
    let _ = std::fs::remove_dir_all(&fx.root);
}

#[test]
fn read_without_uri_is_refused_at_the_guard() {
    let fx = fixture("guard");
    let mut s = Client::spawn(&fx);
    s.discover(&json!({}));
    let frame = s.request("resources/read", json!({}), &json!({}));
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "guard params error: {frame}");
    assert_eq!(error["message"], "resources/read requires a uri");
    drop(s);
    let _ = std::fs::remove_dir_all(&fx.root);
}
