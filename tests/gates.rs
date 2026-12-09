//! The gate battery: half validation (the format's real
//! shapes behave as specified), half adversarial (bad
//! input refuses, and refuses *before* mutating).

use std::fs;
use std::path::{Path, PathBuf};

use qonfig::apply;
use qonfig::dispatch;
use qonfig::parse::{self, Format};
use qonfig::plan::{self, LinkAction, PlanStep};
use serde_json::json;

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "qonfig-gates-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&root).expect("temp root");
    root
}

fn base_with_source(root: &Path) -> PathBuf {
    let base = root.join("base");
    fs::create_dir_all(base.join("cfg")).expect("base cfg");
    fs::write(base.join("cfg/app.conf"), "key = value\n").expect("source file");
    base
}

// ---------- validation half ----------

/// Collapse every whitespace run in shell command strings.
/// The shipped pair's ONE known divergence lives there:
/// the "ssh setup" command is a YAML literal block (tight
/// newlines, trailing newline) in qonfig.yaml and an
/// indented JSON string (continuation lines carry the
/// file's indentation, no trailing newline) in
/// qonfig.jsonc. Same commands, whitespace-only
/// difference — a fixture fact, recorded in the port
/// record. Everything else must match exactly.
fn whitespace_normalized(config: &qonfig::model::Config) -> qonfig::model::Config {
    let mut config = config.clone();
    for task in &mut config.tasks {
        if let qonfig::model::Task::Shell { entries } = task {
            for entry in entries.iter_mut() {
                entry.command = entry
                    .command
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
            }
        }
    }
    config
}

#[test]
fn shipped_twin_fixtures_decode_identically() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (yaml, _) = parse::parse_file(&root.join("qonfig.yaml"), None).expect("yaml fixture");
    let (jsonc, _) = parse::parse_file(&root.join("qonfig.jsonc"), None).expect("jsonc fixture");
    assert_eq!(
        whitespace_normalized(&yaml),
        whitespace_normalized(&jsonc),
        "the shipped twin-format pair must decode identically modulo the one \
         known whitespace-only divergence in the ssh-setup shell command"
    );
    assert!(!yaml.tasks.is_empty());
}

#[test]
fn every_directive_shape_decodes() {
    let text = r#"
- create: ["~/made"]
- clean: ["~/made"]
- link:
    "~/a": cfg/app.conf
    "~/b": null
    "~/c": {path: cfg/app.conf, force: true, relink: true, create: true, relative: true}
- shell:
    - "echo one"
    - ["echo two", "the second"]
    - {command: "echo three", description: "the third", stdout: true}
"#;
    let config = parse::parse_text(text, Format::Yaml).expect("shapes decode");
    assert_eq!(config.tasks.len(), 4);
}

#[test]
fn defaults_replace_not_merge() {
    let text = r#"
- defaults: {link: {force: true, relink: true}}
- link: {"~/a": cfg/app.conf}
- defaults: {link: {create: true}}
- link: {"~/b": cfg/app.conf}
"#;
    let config = parse::parse_text(text, Format::Yaml).expect("defaults decode");
    let (first, second) = match (&config.tasks[0], &config.tasks[1]) {
        (qonfig::model::Task::Link { entries: a }, qonfig::model::Task::Link { entries: b }) => {
            (&a[0], &b[0])
        }
        other => panic!("unexpected tasks: {other:?}"),
    };
    assert!(first.force && first.relink && !first.create);
    // Second defaults replaced the first wholesale:
    // force/relink are gone, only create survives.
    assert!(!second.force && !second.relink && second.create);
}

#[test]
fn plan_dispositions_cover_the_link_lifecycle() {
    let root = temp_root("plan");
    let base = base_with_source(&root);
    let home = root.join("home");
    fs::create_dir_all(&home).expect("home");
    // Already-linked dest:
    let ok_dest = home.join("ok.conf");
    std::os::unix::fs::symlink(base.join("cfg/app.conf"), &ok_dest).expect("seed link");
    // Real-file dest (blocked without force):
    let file_dest = home.join("file.conf");
    fs::write(&file_dest, "mine\n").expect("seed file");
    let text = format!(
        "- link:\n    {}: cfg/app.conf\n    {}: cfg/app.conf\n    {}:\n      path: cfg/app.conf\n      force: true\n",
        home.join("new.conf").display(),
        ok_dest.display(),
        file_dest.display()
    );
    let config = parse::parse_text(&text, Format::Yaml).expect("plan config");
    let the_plan = plan::build_plan(&config, &base);
    let actions: Vec<&LinkAction> = the_plan
        .steps
        .iter()
        .filter_map(|s| match s {
            PlanStep::Link { action, .. } => Some(action),
            _ => None,
        })
        .collect();
    // Link entries plan in sorted-destination order
    // (deterministic by construction); assert the set.
    assert_eq!(actions.len(), 3);
    assert!(actions.iter().any(|a| matches!(a, LinkAction::Create)));
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, LinkAction::AlreadyLinked))
    );
    assert!(actions.iter().any(|a| matches!(a, LinkAction::Replace)));
    assert_eq!(the_plan.blocked_count(), 0);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn apply_round_trip_and_relative_links() {
    let root = temp_root("apply");
    let base = base_with_source(&root);
    let home = root.join("home");
    fs::create_dir_all(&home).expect("home");
    let dest = home.join("app.conf");
    let text = format!(
        "- link:\n    {}:\n      path: cfg/app.conf\n      relative: true\n",
        dest.display()
    );
    let config = parse::parse_text(&text, Format::Yaml).expect("apply config");
    let the_plan = plan::build_plan(&config, &base);
    let report = apply::apply_plan(&the_plan, &base, false).expect("apply");
    assert_eq!(report.applied.len(), 1);
    let target = fs::read_link(&dest).expect("dest is a symlink");
    assert!(!target.is_absolute(), "relative link must be relative");
    assert_eq!(
        dest.canonicalize().expect("resolves"),
        base.join("cfg/app.conf")
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn clean_lists_only_broken_links_into_base() {
    let root = temp_root("clean");
    let base = base_with_source(&root);
    let watched = root.join("watched");
    fs::create_dir_all(&watched).expect("watched");
    // Broken, target inside base → listed.
    std::os::unix::fs::symlink(base.join("cfg/gone.conf"), watched.join("broken-in"))
        .expect("broken in");
    // Broken, target outside base → not listed.
    std::os::unix::fs::symlink(root.join("elsewhere.conf"), watched.join("broken-out"))
        .expect("broken out");
    // Live link into base → not listed.
    std::os::unix::fs::symlink(base.join("cfg/app.conf"), watched.join("live")).expect("live link");
    let found = plan::find_broken_links(&watched, &base);
    assert_eq!(found, vec![watched.join("broken-in")]);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn dispatch_selftest_is_a_true_positive_control() {
    let outcome = dispatch::dispatch("selftest", &json!({})).expect("selftest runs");
    assert_eq!(outcome["ok"], json!(true));
}

// ---------- adversarial half ----------

#[test]
fn unknown_directive_refuses() {
    let err = parse::parse_text("- frobnicate: [x]\n", Format::Yaml).unwrap_err();
    assert_eq!(err.code, "QFG-PARSE");
}

#[test]
fn duplicate_link_destination_refuses() {
    let text = "- link: {\"~/a\": x}\n- link: {\"~/a\": y}\n";
    let err = parse::parse_text(text, Format::Yaml).unwrap_err();
    assert_eq!(err.code, "QFG-VALIDATE");
}

#[test]
fn unterminated_jsonc_comment_refuses() {
    let err = parse::parse_text("[ /* never closed", Format::Jsonc).unwrap_err();
    assert_eq!(err.code, "QFG-PARSE");
}

#[test]
fn comment_markers_inside_jsonc_strings_are_data() {
    let text = r#"[{"shell": ["echo // not a comment /* either */"]}]"#;
    let config = parse::parse_text(text, Format::Jsonc).expect("string content is data");
    assert_eq!(config.tasks.len(), 1);
}

#[test]
fn oversized_config_refuses() {
    let big = format!("- create: [\"{}\"]\n", "x".repeat(4 * 1024 * 1024));
    let err = parse::parse_text(&big, Format::Yaml).unwrap_err();
    assert_eq!(err.code, "QFG-TOO-LARGE");
}

#[test]
fn task_count_cap_refuses() {
    let mut text = String::new();
    for i in 0..(qonfig::model::TASKS_MAX + 1) {
        text.push_str(&format!("- create: [\"~/d{i}\"]\n"));
    }
    let err = parse::parse_text(&text, Format::Yaml).unwrap_err();
    assert_eq!(err.code, "QFG-TOO-LARGE");
}

#[test]
fn source_escaping_base_is_blocked_and_apply_refuses() {
    let root = temp_root("escape");
    let base = base_with_source(&root);
    let outside = root.join("outside.conf");
    fs::write(&outside, "secret\n").expect("outside file");
    let dest = root.join("home/escape.conf");
    let text = format!("- link:\n    {}: ../outside.conf\n", dest.display());
    let config = parse::parse_text(&text, Format::Yaml).expect("escape config parses");
    let the_plan = plan::build_plan(&config, &base);
    assert_eq!(the_plan.blocked_count(), 1);
    let err = apply::apply_plan(&the_plan, &base, false).unwrap_err();
    assert_eq!(err.code, "QFG-APPLY");
    assert!(!dest.exists(), "a refused apply must not create the link");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn blocked_apply_mutates_nothing_at_all() {
    let root = temp_root("atomic");
    let base = base_with_source(&root);
    let home = root.join("home");
    fs::create_dir_all(&home).expect("home");
    let file_dest = home.join("file.conf");
    fs::write(&file_dest, "mine\n").expect("seed file");
    let made = home.join("made");
    let text = format!(
        "- create: [\"{}\"]\n- link:\n    {}: cfg/app.conf\n",
        made.display(),
        file_dest.display()
    );
    let config = parse::parse_text(&text, Format::Yaml).expect("atomic config");
    let the_plan = plan::build_plan(&config, &base);
    assert_eq!(the_plan.blocked_count(), 1);
    assert!(apply::apply_plan(&the_plan, &base, false).is_err());
    assert!(
        !made.exists(),
        "create step must not run when a later step is blocked"
    );
    assert_eq!(
        fs::read_to_string(&file_dest).expect("file intact"),
        "mine\n"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn shell_entries_refuse_by_default_and_run_only_when_enabled() {
    let root = temp_root("shell");
    let base = base_with_source(&root);
    let marker = root.join("marker");
    let text = format!("- shell:\n    - \"touch {}\"\n", marker.display());
    let config = parse::parse_text(&text, Format::Yaml).expect("shell config");
    let the_plan = plan::build_plan(&config, &base);
    let report = apply::apply_plan(&the_plan, &base, false).expect("apply without shell");
    assert_eq!(report.shell_refused, 1);
    assert!(!marker.exists(), "shell must not run by default");
    let report = apply::apply_plan(&the_plan, &base, true).expect("apply with shell");
    assert_eq!(report.shell_ran, 1);
    assert!(marker.exists(), "shell runs when explicitly enabled");
    fs::remove_dir_all(&root).ok();
}
