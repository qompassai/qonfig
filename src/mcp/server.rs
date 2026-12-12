//! The rmcp server: tool surface and handler dispatch.
//!
//! Qonfig is born on the fleet's standardized pattern
//! (D-113): rmcp owns the envelope, the era guard (see
//! `guard`) owns the stdio front door, and this type owns
//! the tools. Domain work lives in `crate::dispatch` —
//! the same dispatch the CLI and the A2A face drive, so
//! every face is one law in three shapes.
//!
//! Modern-only posture lives in two places: the era
//! guard refuses `initialize` before the SDK sees it,
//! and [`ServerHandler::supported_protocol_versions`]
//! pins this handler to 2026-07-28.
//!
//! Failure taxonomy (fleet-wide): params failures return
//! as protocol errors (`-32602`); domain failures return
//! as `isError` content carrying the stable `QFG-*` code
//! as compact JSON. Success payloads are pretty JSON
//! text content.

use std::borrow::Cow;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ExtensionCapabilities,
    Implementation, InitializeResult, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ProtocolVersion, ReadResourceRequestParams, ReadResourceResult, ResourceContents,
    ServerCapabilities, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::app;
use crate::dispatch;

const INSTRUCTIONS: &str = "Qonfig — the estate's dotfile manager, Rust port. It parses \
    qonfig configs (YAML, JSON, JSONC) listing link / clean / create / shell tasks into one \
    unified model, validates them, builds a deterministic dry-run plan against a base \
    directory, and applies it. Six tools: config_parse, config_validate, config_plan, \
    config_apply, scene3d (the config as a 3D graph, rendered in 24-bit colour), and \
    selftest. Safety posture: planning mutates nothing; apply refuses before mutating when \
    any link step is blocked; shell entries are refused unless the caller passes \
    allow_shell=true. Qonfig's own state follows XDG; the files it manages are the user's \
    declared link destinations — its subject matter, not its own state.";

/// The fleet tool-annotation idiom: every tool carries a title and
/// all four behaviour hints, classified from the dispatch handlers.
/// The parse / validate / plan / scene tools mutate nothing.
/// `config_apply` is destructive — its Replace and Clean steps
/// delete existing files and links (a Replace of a directory
/// removes the tree) — and not idempotent, because enabled shell
/// steps re-execute on every apply. `selftest` is not read-only:
/// it performs a real write + apply inside a throwaway temp tree
/// (fully cleaned up, so the net effect is nil and repeats are
/// equivalent). All tools are closed-world (local files only).
fn annotations_for(name: &str) -> ToolAnnotations {
    let (title, read_only, destructive, idempotent) = match name {
        "config_parse" => ("Parse config", true, false, true),
        "config_validate" => ("Validate config", true, false, true),
        "config_plan" => ("Plan config", true, false, true),
        "config_apply" => ("Apply config", false, true, false),
        "scene3d" => ("Render config scene (3D)", true, false, true),
        "selftest" => ("Run self-test", false, false, true),
        _ => ("Qonfig tool", true, false, true),
    };
    ToolAnnotations::from_raw(
        Some(title.to_owned()),
        Some(read_only),
        Some(destructive),
        Some(idempotent),
        Some(false),
    )
}

/// The tool catalog, built from the one source in
/// `crate::dispatch` so the card can never drift from it.
fn tool_definitions() -> Vec<Tool> {
    dispatch::tool_definitions()
        .into_iter()
        .map(|(name, description, input_schema)| {
            let mut tool = Tool::default();
            tool.annotations = Some(annotations_for(name));
            if name == "config_plan" {
                tool.meta = Some(app::tool_ui_meta());
            }
            tool.name = Cow::Owned(name.to_string());
            tool.description = Some(Cow::Owned(description.to_string()));
            tool.input_schema = Arc::new(input_schema);
            tool
        })
        .collect()
}

/// Stateless apart from the apply lock: dispatch calls
/// are pure per call, but two concurrent applies must
/// not interleave mutations, so dispatch is serialized.
pub struct QonfigServer {
    dispatch_lock: Arc<Mutex<()>>,
}

impl QonfigServer {
    pub fn new() -> Self {
        QonfigServer {
            dispatch_lock: Arc::new(Mutex::new(())),
        }
    }
}

impl Default for QonfigServer {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerHandler for QonfigServer {
    fn get_info(&self) -> InitializeResult {
        let mut server_info = Implementation::default();
        server_info.name = "qonfig".to_string();
        server_info.version = env!("CARGO_PKG_VERSION").to_string();
        let mut info = InitializeResult::default();
        info.protocol_version = ProtocolVersion::V_2026_07_28;
        let mut capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .build();
        let mut extensions = ExtensionCapabilities::new();
        extensions.insert(app::UI_EXTENSION_ID.to_string(), app::extension_settings());
        capabilities.extensions = Some(extensions);
        info.capabilities = capabilities;
        info.server_info = server_info;
        info.instructions = Some(INSTRUCTIONS.to_string());
        info
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult {
            tools: tool_definitions(),
            ..Default::default()
        })
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult {
            resources: vec![app::plan_resource()],
            ..Default::default()
        })
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::ReadResourceResponse, ErrorData> {
        if request.uri != app::PLAN_URI {
            return Err(ErrorData::invalid_params(
                format!("unknown resource: {}", request.uri),
                None,
            ));
        }
        let outcome = tokio::task::spawn_blocking(app::render_plan).await;
        match outcome {
            Ok(html) => Ok(
                ReadResourceResult::new(vec![ResourceContents::TextResourceContents {
                    uri: app::PLAN_URI.to_string(),
                    mime_type: Some(app::APP_MIME_TYPE.to_string()),
                    text: html,
                    meta: Some(app::resource_ui_meta()),
                }])
                .into(),
            ),
            Err(join) => Err(ErrorData::internal_error(
                format!("render task failed: {join}"),
                None,
            )),
        }
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.to_string();
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let lock = Arc::clone(&self.dispatch_lock);
        let outcome = tokio::task::spawn_blocking(move || {
            // The lock is held only across the blocking
            // dispatch; poisoning means a prior dispatch
            // panicked — surface it, never swallow it.
            let _guard = lock.blocking_lock();
            dispatch::dispatch(&name, &arguments)
        })
        .await;
        match outcome {
            Ok(Ok(payload)) => Ok(CallToolResult::success(vec![ContentBlock::text(
                serde_json::to_string_pretty(&payload).unwrap_or_default(),
            )])
            .into()),
            Ok(Err(failure)) if failure.is_params => {
                Err(ErrorData::invalid_params(failure.message, None))
            }
            Ok(Err(failure)) => Ok(CallToolResult::error(vec![ContentBlock::text(
                serde_json::to_string(&json!({
                    "error": {"code": failure.code, "message": failure.message}
                }))
                .unwrap_or_default(),
            )])
            .into()),
            Err(join) => Err(ErrorData::internal_error(
                format!("tool task failed: {join}"),
                None,
            )),
        }
    }
}
