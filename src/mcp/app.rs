//! The MCP Apps surface (SEP-1865, `io.modelcontextprotocol/ui`).
//!
//! One read-only App: the config plan view. The server
//! advertises the Apps extension in its capabilities, declares
//! the plan as an ordinary `ui://` resource carrying the Apps
//! MIME type, and links it from `config_plan` via the tool's
//! `_meta.ui.resourceUri`. The HTML is a single self-contained
//! file (no external origins — the resource's `_meta.ui.csp`
//! allows none) rendered at read time from a fresh
//! `config_plan` dispatch over the discovered default config.
//!
//! The render bound: a resource read parses exactly one file —
//! the discovered default config — and stats the destinations
//! it declares, exactly as a `config_plan` call does. Planning
//! mutates nothing: a read never applies, never runs shell
//! entries, and never writes. With no default config in place
//! the payload is the explicit empty state.
//!
//! Graceful degradation is structural, not a fallback path:
//! `config_plan` keeps returning its complete result as
//! ordinary text whether or not the client declared the
//! extension. The App is an enhancement for hosts that render
//! it, never the only path to the data.

use rmcp::model::{MetaObject, Resource};
use serde_json::{Map, Value, json};

use crate::dispatch;
use crate::parse;

/// The Apps extension identifier (SEP-1865).
pub const UI_EXTENSION_ID: &str = "io.modelcontextprotocol/ui";

/// The one Apps resource this server serves.
pub const PLAN_URI: &str = "ui://qonfig/config-plan";

/// The Apps profile MIME type the plan view is served as.
pub const APP_MIME_TYPE: &str = "text/html;profile=mcp-app";

/// The settings object advertised for the extension: the MIME
/// types this server can serve as Apps.
pub fn extension_settings() -> Map<String, Value> {
    let mut settings = Map::new();
    settings.insert(
        "mimeTypes".to_string(),
        json!(["text/html;profile=mcp-app"]),
    );
    settings
}

/// The resource-level `_meta` for the plan view: the Apps `ui`
/// object. The page is fully self-contained, so the CSP allows
/// no external origins of any kind and no host permissions are
/// requested.
pub fn resource_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert(
        "ui".to_string(),
        json!({
            "csp": {
                "connectDomains": [],
                "resourceDomains": [],
                "frameDomains": [],
                "baseUriDomains": [],
            },
            "permissions": {},
        }),
    );
    meta
}

/// The tool-level `_meta` linking a tool to its App resource.
pub fn tool_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert("ui".to_string(), json!({"resourceUri": PLAN_URI}));
    meta
}

/// The config plan as a listable resource.
pub fn plan_resource() -> Resource {
    let mut resource = Resource::new(PLAN_URI, "config-plan");
    resource.title = Some("Config plan".to_string());
    resource.description = Some(
        "The deterministic dry-run plan for the discovered default qonfig config, \
         rendered as an MCP App: per-entry link actions, directories to create, \
         broken links a clean would remove, and gated shell steps. The same plan \
         is available as ordinary text from the config_plan tool."
            .to_string(),
    );
    resource.mime_type = Some(APP_MIME_TYPE.to_string());
    resource.meta = Some(resource_ui_meta());
    resource
}

/// Render the plan view from a fresh `config_plan` dispatch
/// over the discovered default config, taken at read time.
/// With no default config in place the payload is the explicit
/// empty state; a config that no longer parses carries its
/// typed refusal in the payload instead of failing the read.
pub fn render_plan() -> String {
    render_page(&plan_payload())
}

fn plan_payload() -> Value {
    let Some(config_path) = parse::default_config_path() else {
        return json!({"state": "no_config", "path": Value::Null});
    };
    let path_text = config_path.display().to_string();
    if !config_path.exists() {
        return json!({"state": "no_config", "path": path_text});
    }
    let Some(home) = std::env::var_os("HOME") else {
        return json!({
            "state": "error",
            "path": path_text,
            "error": {
                "code": crate::error::code::ARG,
                "message": "HOME is not set; no base directory to plan against",
            },
        });
    };
    let base_dir = home.to_string_lossy().into_owned();
    let parsed = dispatch::dispatch("config_parse", &json!({"path": path_text}));
    let planned = dispatch::dispatch(
        "config_plan",
        &json!({"path": path_text, "base_dir": base_dir}),
    );
    match (parsed, planned) {
        (Ok(parse), Ok(mut plan)) => {
            if let Some(object) = plan.as_object_mut() {
                object.insert("state".to_string(), json!("plan"));
                object.insert("path".to_string(), json!(path_text));
                object.insert("format".to_string(), parse["format"].clone());
                object.insert("tasks".to_string(), parse["tasks"].clone());
            }
            plan
        }
        (Err(failure), _) | (_, Err(failure)) => json!({
            "state": "error",
            "path": path_text,
            "error": {"code": failure.code, "message": failure.message},
        }),
    }
}

/// Fill the page template with one payload.
fn render_page(payload: &Value) -> String {
    embed_payload(payload)
}

/// Embed a JSON payload in the page. The payload rides in an
/// `application/json` script block; `<` is escaped so a config
/// path, link destination, or shell command can never close
/// the block early.
fn embed_payload(payload: &Value) -> String {
    let raw = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let safe = raw.replace('<', "\\u003c");
    PAGE.replace("__PLAN_PAYLOAD__", &safe)
}

const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Qonfig — config plan</title>
<style>
  body { font-family: system-ui, sans-serif; margin: 1rem; color: #1a1a1a; }
  h1 { font-size: 1.15rem; margin: 0 0 .25rem; }
  .sub { color: #555; font-size: .85rem; margin-bottom: .75rem; }
  .chips { display: flex; flex-wrap: wrap; gap: .4rem; margin-bottom: .9rem; }
  .chip { border: 1px solid #bbb; border-radius: 999px; padding: .15rem .6rem; font-size: .8rem; }
  .chip.blocked { border-color: #b3261e; color: #b3261e; }
  table { border-collapse: collapse; width: 100%; font-size: .85rem; }
  th, td { border-bottom: 1px solid #ddd; text-align: left; padding: .3rem .45rem; vertical-align: top; }
  .empty, .error { font-size: .85rem; }
  .error { color: #b3261e; }
  .mono { font-family: ui-monospace, monospace; font-size: .8rem; }
</style>
</head>
<body>
<h1>Config plan</h1>
<div class="sub" id="sub">Loading plan…</div>
<div class="chips" id="chips"></div>
<div id="steps"></div>
<script type="application/json" id="plan-data">__PLAN_PAYLOAD__</script>
<script>
"use strict";
function esc(s) {
  return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
    return {"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c];
  });
}
function chip(label, value, cls) {
  var span = document.createElement("span");
  span.className = "chip" + (cls ? " " + cls : "");
  span.textContent = label + ": " + value;
  return span;
}
function describe(step) {
  if (step.step === "create_dir") {
    return ["create dir", step.path, step.already_exists ? "already exists" : "to create"];
  }
  if (step.step === "clean_dir") {
    var n = (step.broken_links || []).length;
    return ["clean dir", step.dir, n + " broken link" + (n === 1 ? "" : "s")];
  }
  if (step.step === "link") {
    var a = step.action || {};
    var detail = a.action || "";
    if (a.action === "blocked") detail += " — " + (a.reason || "");
    if (a.action === "relink") detail += " — was " + (a.current_target || "");
    return ["link", (step.dest || "") + " ← " + (step.source || ""), detail];
  }
  if (step.step === "shell") {
    return ["shell", step.command, step.gated ? "gated" : "ungated"];
  }
  return [step.step || "step", "", ""];
}
function render(payload) {
  var sub = document.getElementById("sub");
  var chips = document.getElementById("chips");
  var box = document.getElementById("steps");
  chips.innerHTML = "";
  box.innerHTML = "";
  if (!payload || payload.state === "no_config") {
    sub.textContent = "No default qonfig config found.";
    var p = document.createElement("p");
    p.className = "empty";
    p.textContent = "Place a config at the default discovery path " +
      "($XDG_CONFIG_HOME/qonfig/qonfig.yaml) and its plan renders here. " +
      "The config_plan tool plans any config by path in the meantime.";
    box.appendChild(p);
    return;
  }
  sub.textContent = payload.path || "";
  if (payload.state === "error") {
    var err = document.createElement("p");
    err.className = "error";
    err.textContent = (payload.error && payload.error.message) || "the config could not be planned";
    box.appendChild(err);
    return;
  }
  var steps = payload.steps || [];
  if (payload.format != null) chips.appendChild(chip("format", payload.format));
  if (payload.tasks != null) chips.appendChild(chip("tasks", payload.tasks));
  chips.appendChild(chip("steps", steps.length));
  chips.appendChild(chip("blocked", payload.blocked || 0, (payload.blocked || 0) > 0 ? "blocked" : ""));
  if (payload.base_dir) chips.appendChild(chip("base", payload.base_dir));
  var table = document.createElement("table");
  table.innerHTML = "<thead><tr><th>Step</th><th>Target</th><th>Action</th></tr></thead>";
  var tbody = document.createElement("tbody");
  steps.forEach(function (s) {
    var d = describe(s);
    var tr = document.createElement("tr");
    tr.innerHTML = "<td>" + esc(d[0]) + '</td><td class="mono">' + esc(d[1]) +
      "</td><td>" + esc(d[2]) + "</td>";
    tbody.appendChild(tr);
  });
  table.appendChild(tbody);
  box.appendChild(table);
}
var initial = JSON.parse(document.getElementById("plan-data").textContent);
render(initial);
// MCP Apps bridge (SEP-1865): when a host renders this page, it
// answers ui/initialize over postMessage; the app may then ask
// the host to call config_plan for the embedded config and push
// a fresh plan back. If no host answers, the embedded snapshot
// above stands — degradation is the default.
(function () {
  if (window.parent === window) return;
  if (!initial.path || !initial.base_dir) return;
  var nextId = 1;
  var pending = {};
  window.addEventListener("message", function (ev) {
    var msg = ev.data;
    if (!msg || msg.jsonrpc !== "2.0") return;
    if (msg.id != null && pending[msg.id]) {
      var done = pending[msg.id];
      delete pending[msg.id];
      done(msg.result);
    } else if (msg.method === "ui/notifications/tool-result") {
      var content = (msg.params && msg.params.content) || [];
      for (var i = 0; i < content.length; i++) {
        if (content[i].type === "text") {
          try {
            var value = JSON.parse(content[i].text);
            if (value && value.steps) {
              value.state = "plan";
              value.path = initial.path;
              value.format = initial.format;
              value.tasks = initial.tasks;
              render(value);
            }
          } catch (e) { /* keep the embedded snapshot */ }
        }
      }
    }
  });
  function send(method, params) {
    return new Promise(function (resolve) {
      var id = nextId++;
      pending[id] = resolve;
      window.parent.postMessage({jsonrpc: "2.0", id: id, method: method, params: params}, "*");
    });
  }
  function textOf(result) {
    var content = (result && result.content) || [];
    for (var i = 0; i < content.length; i++) {
      if (content[i].type === "text") return content[i].text;
    }
    return null;
  }
  send("ui/initialize", {
    protocolVersion: "2026-01-26",
    appInfo: {name: "qonfig-config-plan", version: "1"},
    appCapabilities: {}
  }).then(function () {
    return send("tools/call", {name: "config_plan", arguments: {path: initial.path, base_dir: initial.base_dir}});
  }).then(function (result) {
    var text = textOf(result);
    if (text) {
      try {
        var value = JSON.parse(text);
        value.state = "plan";
        value.path = initial.path;
        value.format = initial.format;
        value.tasks = initial.tasks;
        render(value);
      } catch (e) { /* keep snapshot */ }
    }
  }).catch(function () { /* embedded snapshot stands */ });
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_cannot_close_the_script_block() {
        let payload = json!({"x": "</script><script>alert(1)</script>"});
        let page = render_page(&payload);
        // The only literal closing script tags are the template's own two.
        assert_eq!(page.matches("</script>").count(), 2);
        assert!(page.contains("\\u003c/script>"));
    }

    #[test]
    fn plan_resource_carries_the_apps_shape() {
        let resource = plan_resource();
        assert_eq!(resource.uri, PLAN_URI);
        assert_eq!(resource.mime_type.as_deref(), Some(APP_MIME_TYPE));
        let meta = resource.meta.expect("resource _meta");
        let ui = meta.get("ui").expect("ui object");
        assert_eq!(ui["csp"]["connectDomains"], json!([]));
        assert_eq!(ui["csp"]["resourceDomains"], json!([]));
        assert_eq!(ui["csp"]["frameDomains"], json!([]));
        assert_eq!(ui["csp"]["baseUriDomains"], json!([]));
        assert_eq!(ui["permissions"], json!({}));
    }

    #[test]
    fn extension_settings_name_the_apps_mime_type() {
        let settings = extension_settings();
        assert_eq!(settings["mimeTypes"], json!([APP_MIME_TYPE]));
    }

    #[test]
    fn page_has_no_external_references() {
        let page = render_page(&json!({"state": "no_config", "path": Value::Null}));
        assert!(page.contains("id=\"plan-data\""));
        assert!(!page.contains("src=\"http"), "no external resources");
        assert!(!page.contains("href=\"http"), "no external links");
    }
}
