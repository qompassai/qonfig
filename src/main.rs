//! The qonfig CLI: the hand surface over the same
//! dispatch the MCP and A2A faces serve.
//!
//! Subcommands: parse | validate | plan | apply |
//! serve | a2a | tui | tools-list | card | server-json |
//! server-card | selftest. The Python tool's flag shape
//! (`qonfig -d DIR -c FILE`) is kept as an apply.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::{Value, json};

use qonfig::card;
use qonfig::dispatch;
use qonfig::error::{QfgError, QfgResult};
use qonfig::parse;
use qonfig::scene::Camera;
use qonfig::tui;

struct Args {
    command: Option<String>,
    config: Option<String>,
    base: Option<String>,
    format: Option<String>,
    allow_shell: bool,
    bind: Option<String>,
    dump_frame: bool,
    png: Option<String>,
    png_scale: usize,
    azimuth_deg: f64,
    elevation_deg: f64,
    distance: f64,
    cols: usize,
    rows: usize,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            command: None,
            config: None,
            base: None,
            format: None,
            allow_shell: false,
            bind: None,
            dump_frame: false,
            png: None,
            png_scale: 6,
            azimuth_deg: 34.0,
            elevation_deg: 26.0,
            distance: 62.0,
            cols: 110,
            rows: 32,
        }
    }
}

fn parse_args(argv: &[String]) -> QfgResult<Args> {
    let mut args = Args::default();
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        let take = |i: &mut usize| -> QfgResult<String> {
            *i += 1;
            argv.get(*i)
                .cloned()
                .ok_or_else(|| QfgError::arg(format!("missing value after {arg}")))
        };
        match arg.as_str() {
            "-c" | "--config" | "--config-file" => args.config = Some(take(&mut i)?),
            "-d" | "--base" | "--base-directory" => args.base = Some(take(&mut i)?),
            "--format" => args.format = Some(take(&mut i)?),
            "--allow-shell" => args.allow_shell = true,
            "--bind" => args.bind = Some(take(&mut i)?),
            "--dump-frame" => args.dump_frame = true,
            "--png" => args.png = Some(take(&mut i)?),
            "--png-scale" => {
                args.png_scale = take(&mut i)?
                    .parse()
                    .map_err(|_| QfgError::arg("--png-scale must be a number"))?;
            }
            "--azimuth" => {
                args.azimuth_deg = take(&mut i)?
                    .parse()
                    .map_err(|_| QfgError::arg("--azimuth must be a number"))?;
            }
            "--elevation" => {
                args.elevation_deg = take(&mut i)?
                    .parse()
                    .map_err(|_| QfgError::arg("--elevation must be a number"))?;
            }
            "--distance" => {
                args.distance = take(&mut i)?
                    .parse()
                    .map_err(|_| QfgError::arg("--distance must be a number"))?;
            }
            "--cols" => {
                args.cols = take(&mut i)?
                    .parse()
                    .map_err(|_| QfgError::arg("--cols must be a number"))?;
            }
            "--rows" => {
                args.rows = take(&mut i)?
                    .parse()
                    .map_err(|_| QfgError::arg("--rows must be a number"))?;
            }
            "-h" | "--help" => {
                print_usage();
                std::process::exit(0);
            }
            other if other.starts_with('-') => {
                return Err(QfgError::arg(format!("unknown flag {other}")));
            }
            other => {
                if args.command.is_some() {
                    return Err(QfgError::arg(format!("unexpected argument {other}")));
                }
                args.command = Some(other.to_string());
            }
        }
        i += 1;
    }
    Ok(args)
}

fn print_usage() {
    eprintln!(
        "qonfig — dotfile manager (Rust port)\n\
         usage: qonfig <command> [options]\n\
         commands: parse | validate | plan | apply | serve | a2a | tui |\n\
         tools-list | card | server-json | server-card | selftest\n\
         options: -c/--config FILE  -d/--base DIR  --format yaml|json|jsonc\n\
         --allow-shell  --bind ADDR  --dump-frame  --png PATH\n\
         --azimuth N  --elevation N  --distance N  --cols N  --rows N\n\
         legacy: qonfig -d DIR -c FILE  ==  apply"
    );
}

/// Build the dispatch arguments shared by the config verbs.
fn tool_args(args: &Args) -> Value {
    let mut map = serde_json::Map::new();
    if let Some(config) = &args.config {
        map.insert("path".to_string(), json!(config));
    }
    if let Some(base) = &args.base {
        map.insert("base_dir".to_string(), json!(base));
    }
    if let Some(format) = &args.format {
        map.insert("format".to_string(), json!(format));
    }
    if args.allow_shell {
        map.insert("allow_shell".to_string(), json!(true));
    }
    Value::Object(map)
}

fn print_json(value: &Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_default()
    );
}

fn run_tool(name: &str, args: &Args) -> QfgResult<()> {
    match dispatch::dispatch(name, &tool_args(args)) {
        Ok(payload) => {
            print_json(&payload);
            Ok(())
        }
        Err(failure) => Err(QfgError::new(failure.code, failure.message)),
    }
}

fn load_for_tui(args: &Args) -> QfgResult<qonfig::model::Config> {
    let path = match &args.config {
        Some(path) => PathBuf::from(path),
        None => parse::default_config_path()
            .ok_or_else(|| QfgError::arg("no --config and no HOME for discovery"))?,
    };
    let format = match &args.format {
        Some(name) => Some(parse::Format::from_name(name)?),
        None => None,
    };
    Ok(parse::parse_file(&path, format)?.0)
}

fn camera(args: &Args) -> Camera {
    Camera {
        azimuth: args.azimuth_deg.to_radians(),
        elevation: args.elevation_deg.to_radians(),
        distance: args.distance,
    }
}

fn run(args: Args) -> QfgResult<()> {
    let command = args.command.as_deref();
    match command {
        Some("parse") => run_tool("config_parse", &args),
        Some("validate") => run_tool("config_validate", &args),
        Some("plan") => run_tool("config_plan", &args),
        Some("apply") => run_tool("config_apply", &args),
        Some("selftest") => run_tool("selftest", &args),
        Some("serve") => {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|e| QfgError::io(format!("cannot start runtime: {e}")))?;
            runtime.block_on(qonfig::mcp::run())
        }
        Some("a2a") => {
            let bind = qonfig::server_config::resolve_bind(args.bind.as_deref())?;
            qonfig::a2a::run(&bind)
        }
        Some("tui") => {
            let config = load_for_tui(&args)?;
            let camera = camera(&args);
            if let Some(png) = &args.png {
                tui::write_png(
                    &config,
                    &camera,
                    args.cols,
                    args.rows,
                    args.png_scale,
                    &PathBuf::from(png),
                )?;
            }
            if args.dump_frame {
                tui::dump_frame(&config, &camera, args.cols, args.rows)
            } else if args.png.is_some() {
                Ok(())
            } else {
                tui::interactive(&config, camera)
            }
        }
        Some("tools-list") => {
            print_json(&card::tools_list_json());
            Ok(())
        }
        Some("card") => {
            print_json(&card::agent_card());
            Ok(())
        }
        Some("server-json") => {
            print_json(&card::server_json());
            Ok(())
        }
        Some("server-card") => {
            print_json(&card::server_card());
            Ok(())
        }
        Some(other) => Err(QfgError::arg(format!("unknown command {other}"))),
        None => {
            // Legacy shape: `qonfig -d DIR -c FILE` applies.
            if args.config.is_some() && args.base.is_some() {
                run_tool("config_apply", &args)
            } else {
                print_usage();
                Err(QfgError::arg("a command (or -d DIR -c FILE) is required"))
            }
        }
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let outcome = parse_args(&argv).and_then(run);
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "{}",
                serde_json::to_string(&json!({
                    "error": {"code": error.code, "message": error.message}
                }))
                .unwrap_or_default()
            );
            ExitCode::FAILURE
        }
    }
}
