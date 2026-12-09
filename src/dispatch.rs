//! The tool surface: one dispatch shared by the CLI, the
//! MCP face, and the A2A face, so every face returns
//! identical results for identical calls.
//!
//! Failure taxonomy (fleet-wide): params failures carry
//! `is_params` (protocol `-32602` on the MCP face); domain
//! failures carry their stable `QFG-*` code.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::apply;
use crate::error::QfgError;
use crate::model::Config;
use crate::parse::{self, Format};
use crate::plan;
use crate::render;
use crate::scene::{self, Camera};

/// One tool failure.
#[derive(Debug)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
    pub is_params: bool,
}

impl Failure {
    fn params(message: impl Into<String>) -> Failure {
        Failure {
            code: crate::error::code::ARG,
            message: message.into(),
            is_params: true,
        }
    }

    fn domain(error: QfgError) -> Failure {
        Failure {
            code: error.code,
            message: error.message,
            is_params: false,
        }
    }
}

pub type DispatchResult = Result<Value, Failure>;

fn s() -> Value {
    json!({"type": "string"})
}

fn b() -> Value {
    json!({"type": "boolean"})
}

fn n() -> Value {
    json!({"type": "number"})
}

/// Build one schema object from (name, schema) pairs + required.
fn schema(props: &[(&str, Value)], required: &[&str]) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("type".to_string(), json!("object"));
    let mut properties = Map::new();
    for (name, prop) in props {
        properties.insert((*name).to_string(), prop.clone());
    }
    map.insert("properties".to_string(), Value::Object(properties));
    if !required.is_empty() {
        map.insert(
            "required".to_string(),
            Value::Array(required.iter().map(|r| json!(r)).collect()),
        );
    }
    map.insert("additionalProperties".to_string(), json!(false));
    map
}

/// The tool catalogue: (name, description, input schema).
/// The MCP server and the card generator both read this —
/// there is one source for the surface.
pub fn tool_definitions() -> Vec<(&'static str, &'static str, Map<String, Value>)> {
    vec![
        (
            "config_parse",
            "Parse a qonfig config (YAML, JSON, or JSONC) into the unified task model and report its shape: format, task count, per-directive counts. Pass `path` or `text` (+ `format`).",
            schema(&[("path", s()), ("text", s()), ("format", s())], &[]),
        ),
        (
            "config_validate",
            "Validate a config without planning or mutating: returns {valid, errors} as data — malformed shapes, unknown directives, duplicate link destinations, empty shell commands. Pass `path` or `text` (+ `format`).",
            schema(&[("path", s()), ("text", s()), ("format", s())], &[]),
        ),
        (
            "config_plan",
            "Build the deterministic dry-run plan for a config against a base directory: per-entry link actions (create / already-linked / relink / replace / blocked with reason), dirs to create, broken links a clean would remove, and shell steps (always gated). Mutates nothing.",
            schema(
                &[
                    ("path", s()),
                    ("text", s()),
                    ("format", s()),
                    ("base_dir", s()),
                ],
                &["base_dir"],
            ),
        ),
        (
            "config_apply",
            "Execute the plan for a config against a base directory. Refuses before mutating if any link step is blocked. Shell entries are REFUSED unless `allow_shell` is true — the port never runs shell entries by default.",
            schema(
                &[
                    ("path", s()),
                    ("text", s()),
                    ("format", s()),
                    ("base_dir", s()),
                    ("allow_shell", b()),
                ],
                &["base_dir"],
            ),
        ),
        (
            "scene3d",
            "Render the config's 3D scene (directive layers in depth, link edges source → destination) from an orbit camera as 24-bit-colour half-block text. Optional azimuth_deg / elevation_deg / distance / cols / rows.",
            schema(
                &[
                    ("path", s()),
                    ("text", s()),
                    ("format", s()),
                    ("azimuth_deg", n()),
                    ("elevation_deg", n()),
                    ("distance", n()),
                    ("cols", n()),
                    ("rows", n()),
                ],
                &[],
            ),
        ),
        (
            "selftest",
            "Positive control: in a throwaway temp dir, write twin YAML + JSONC configs, prove they decode identically, plan and apply against a temp base, verify the link, and prove a shell entry is refused by default. Composes only the proven operations.",
            schema(&[], &[]),
        ),
    ]
}

/// The tool names, in catalogue order.
pub fn tool_names() -> Vec<&'static str> {
    tool_definitions()
        .iter()
        .map(|(name, _, _)| *name)
        .collect()
}

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::to_string)
}

fn arg_bool(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn arg_f64(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(Value::as_f64)
}

/// Load the config named by `path` or `text` (+ `format`).
fn load_config(args: &Value) -> Result<(Config, Format), Failure> {
    let format = match arg_str(args, "format") {
        Some(name) => Some(Format::from_name(&name).map_err(Failure::domain)?),
        None => None,
    };
    match (arg_str(args, "path"), arg_str(args, "text")) {
        (Some(path), None) => parse::parse_file(Path::new(&path), format).map_err(Failure::domain),
        (None, Some(text)) => {
            let format = format.unwrap_or(Format::Yaml);
            parse::parse_text(&text, format)
                .map(|c| (c, format))
                .map_err(Failure::domain)
        }
        (Some(_), Some(_)) => Err(Failure::params("pass exactly one of `path` or `text`")),
        (None, None) => {
            let path = parse::default_config_path()
                .ok_or_else(|| Failure::params("no `path` or `text`, and no HOME for discovery"))?;
            parse::parse_file(&path, format).map_err(Failure::domain)
        }
    }
}

fn require_base_dir(args: &Value) -> Result<PathBuf, Failure> {
    arg_str(args, "base_dir")
        .map(PathBuf::from)
        .ok_or_else(|| Failure::params("`base_dir` is required"))
}

/// Dispatch one tool call.
pub fn dispatch(name: &str, args: &Value) -> DispatchResult {
    match name {
        "config_parse" => {
            let (config, format) = load_config(args)?;
            Ok(json!({
                "format": format.name(),
                "tasks": config.tasks.len(),
                "counts": config.counts(),
            }))
        }
        "config_validate" => match load_config(args) {
            Ok((config, format)) => Ok(json!({
                "valid": true,
                "format": format.name(),
                "tasks": config.tasks.len(),
                "errors": [],
            })),
            Err(failure) if !failure.is_params => Ok(json!({
                "valid": false,
                "errors": [{"code": failure.code, "message": failure.message}],
            })),
            Err(failure) => Err(failure),
        },
        "config_plan" => {
            let (config, _) = load_config(args)?;
            let base = require_base_dir(args)?;
            let the_plan = plan::build_plan(&config, &base);
            Ok(json!({
                "base_dir": the_plan.base_dir,
                "steps": the_plan.steps,
                "blocked": the_plan.blocked_count(),
            }))
        }
        "config_apply" => {
            let (config, _) = load_config(args)?;
            let base = require_base_dir(args)?;
            let the_plan = plan::build_plan(&config, &base);
            let report = apply::apply_plan(&the_plan, &base, arg_bool(args, "allow_shell"))
                .map_err(Failure::domain)?;
            Ok(serde_json::to_value(&report).unwrap_or_else(|_| json!({})))
        }
        "scene3d" => {
            let (config, _) = load_config(args)?;
            let mut camera = Camera::default();
            if let Some(deg) = arg_f64(args, "azimuth_deg") {
                camera.azimuth = deg.to_radians();
            }
            if let Some(deg) = arg_f64(args, "elevation_deg") {
                camera.elevation = deg.to_radians();
            }
            if let Some(d) = arg_f64(args, "distance") {
                camera.distance = d.clamp(20.0, 200.0);
            }
            let cols = arg_f64(args, "cols").unwrap_or(100.0) as usize;
            let rows = arg_f64(args, "rows").unwrap_or(30.0) as usize;
            let scene = scene::build_scene(&config);
            let frame = render::render(&scene, &camera, cols, rows).map_err(Failure::domain)?;
            Ok(json!({
                "nodes": scene.nodes.len(),
                "edges": scene.edges.len(),
                "cols": cols,
                "rows": rows,
                "frame": frame.to_ansi(),
            }))
        }
        "selftest" => selftest(),
        _ => Err(Failure::params(format!("unknown tool {name:?}"))),
    }
}

/// The positive control, composed of proven operations
/// against a throwaway temp tree.
fn selftest() -> DispatchResult {
    let root = std::env::temp_dir().join(format!(
        "qonfig-selftest-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let outcome = selftest_run(&root);
    let _ = std::fs::remove_dir_all(&root);
    outcome
}

fn selftest_run(root: &Path) -> DispatchResult {
    let base = root.join("base");
    let home = root.join("home");
    std::fs::create_dir_all(base.join("cfg")).map_err(|e| Failure::domain(e.into()))?;
    std::fs::create_dir_all(&home).map_err(|e| Failure::domain(e.into()))?;
    std::fs::write(base.join("cfg/app.conf"), "key = value\n")
        .map_err(|e| Failure::domain(e.into()))?;
    let dest = home.join("app.conf");
    let yaml = format!(
        "- link:\n    {}:\n      path: cfg/app.conf\n      create: true\n- shell:\n    - command: \"touch {}/SHOULD_NOT_EXIST\"\n",
        dest.display(),
        root.display()
    );
    let jsonc = format!(
        "// twin of the yaml arm\n[\n  {{ \"link\": {{ \"{}\": {{ \"path\": \"cfg/app.conf\", \"create\": true }} }} }},\n  {{ \"shell\": [ {{ \"command\": \"touch {}/SHOULD_NOT_EXIST\" }} ] }},\n]\n",
        dest.display(),
        root.display()
    );
    let from_yaml = parse::parse_text(&yaml, Format::Yaml).map_err(Failure::domain)?;
    let from_jsonc = parse::parse_text(&jsonc, Format::Jsonc).map_err(Failure::domain)?;
    if from_yaml != from_jsonc {
        return Err(Failure::domain(QfgError::validate(
            "selftest: twin formats decoded differently",
        )));
    }
    // HOME points at the real home in this process; the
    // dest above is absolute, so resolution is unaffected.
    let the_plan = plan::build_plan(&from_yaml, &base);
    if the_plan.blocked_count() != 0 {
        return Err(Failure::domain(QfgError::validate(
            "selftest: plan unexpectedly blocked",
        )));
    }
    let report = apply::apply_plan(&the_plan, &base, false).map_err(Failure::domain)?;
    let linked = std::fs::read_link(&dest)
        .map(|t| t == base.join("cfg/app.conf"))
        .unwrap_or(false);
    let shell_marker_absent = !root.join("SHOULD_NOT_EXIST").exists();
    Ok(json!({
        "ok": linked && shell_marker_absent && report.shell_refused == 1,
        "checks": {
            "twin_formats_identical": true,
            "plan_unblocked": true,
            "link_created": linked,
            "shell_refused_by_default": report.shell_refused == 1 && shell_marker_absent,
        },
        "applied": report.applied,
    }))
}
