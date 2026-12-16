//! Qonfig — the dotfile manager, Rust port.
//!
//! One library core (parse → validate → plan → apply
//! over a unified task model, plus the 3D scene of a
//! config) with three faces over it: the CLI, an MCP
//! server (rmcp, modern era 2026-07-28 only), and an
//! A2A HTTP face — all returning identical results from
//! the one dispatch in `dispatch`. The TUI renders the
//! scene in 24-bit colour.
//!
//! Qonfig's own state follows the XDG Base Directory
//! spec by default (rootless; rootfull XDG is opt-in
//! only). The files qonfig *manages* — the user's
//! declared link destinations — are its subject matter,
//! not its own state, and follow the config's word.

#![forbid(unsafe_code)]

pub mod a2a;
pub mod apply;
pub mod card;
pub mod dispatch;
pub mod error;
pub mod mcp;
pub mod model;
pub mod parse;
pub mod plan;
pub mod render;
pub mod scene;
pub mod server_config;
pub mod tui;
