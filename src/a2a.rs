//! The A2A face: HTTP JSON-RPC over std::net, localhost
//! by default (the spina pattern).
//!
//! One dispatch backs both faces: a `message/send` whose
//! data part names a tool (`{"tool", "arguments"}`) runs
//! exactly the MCP tool of that name and completes its
//! task synchronously with the result as a data part.
//! Tasks are kept in a bounded in-memory store so
//! `tasks/get` can re-read them; `tasks/cancel` refuses
//! (-32002) because tasks here complete synchronously.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::card;
use crate::dispatch;
use crate::error::{QfgError, QfgResult, code};

/// Request bodies are tool calls carrying at most a
/// config text: bounded by the config cap plus envelope.
const REQUEST_BYTES_MAX: usize = 6 * 1024 * 1024;
const TASKS_KEPT_MAX: usize = 128;
const CONNECTION_READ_TIMEOUT: Duration = Duration::from_secs(30);

static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(1);

type TaskStore = Mutex<BTreeMap<String, Value>>;

/// Bind and serve until the process is stopped.
pub fn run(bind: &str) -> QfgResult<()> {
    let listener =
        TcpListener::bind(bind).map_err(|e| QfgError::io(format!("cannot bind {bind}: {e}")))?;
    let tasks: TaskStore = Mutex::new(BTreeMap::new());
    eprintln!("qonfig: a2a listening on {bind}");
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let store_ref = &tasks;
                if let Err(error) = handle_connection(stream, store_ref) {
                    eprintln!("qonfig: a2a connection error: {error}");
                }
            }
            Err(error) => eprintln!("qonfig: a2a accept error: {error}"),
        }
    }
    Ok(())
}

fn handle_connection(mut stream: TcpStream, tasks: &TaskStore) -> QfgResult<()> {
    stream.set_read_timeout(Some(CONNECTION_READ_TIMEOUT))?;
    let (method, path, body) = read_request(&mut stream)?;
    let (status, payload) = match (method.as_str(), path.as_str()) {
        ("GET", "/.well-known/agent-card.json") => (200, card::agent_card()),
        ("POST", "/") | ("POST", "") => (200, handle_rpc(&body, tasks)),
        _ => (
            404,
            json!({"error": {"code": code::PROTOCOL, "message": "not found"}}),
        ),
    };
    let text = serde_json::to_string(&payload).unwrap_or_default();
    let response = format!(
        "HTTP/1.1 {status} OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
        text.len()
    );
    stream.write_all(response.as_bytes())?;
    Ok(())
}

/// Read one HTTP request: request line, headers, and a
/// Content-Length body, all bounded.
fn read_request(stream: &mut TcpStream) -> QfgResult<(String, String, Vec<u8>)> {
    let mut head = Vec::with_capacity(4096);
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16 * 1024 {
            return Err(QfgError::new(code::PROTOCOL, "request head too large"));
        }
        let n = stream.read(&mut byte)?;
        if n == 0 {
            return Err(QfgError::io("connection closed mid-request"));
        }
        head.push(byte[0]);
    }
    let head_text = String::from_utf8_lossy(&head).into_owned();
    let mut lines = head_text.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let mut content_length: usize = 0;
    for line in lines {
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = value.trim().parse().unwrap_or(0);
        }
    }
    if content_length > REQUEST_BYTES_MAX {
        return Err(QfgError::new(code::TOO_LARGE, "request body too large"));
    }
    let mut body = vec![0u8; content_length];
    stream.read_exact(&mut body)?;
    Ok((method, path, body))
}

fn rpc_error(id: &Value, code_num: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code_num, "message": message}})
}

fn handle_rpc(body: &[u8], tasks: &TaskStore) -> Value {
    let Ok(request) = serde_json::from_slice::<Value>(body) else {
        return rpc_error(&Value::Null, -32700, "parse error");
    };
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    match method {
        "message/send" => message_send(&id, &params, tasks),
        "tasks/get" => {
            let task_id = params.get("id").and_then(Value::as_str).unwrap_or("");
            let store = tasks.lock().expect("task store poisoned");
            match store.get(task_id) {
                Some(task) => json!({"jsonrpc": "2.0", "id": id, "result": task}),
                None => rpc_error(&id, -32001, "task not found"),
            }
        }
        "tasks/list" => {
            let store = tasks.lock().expect("task store poisoned");
            let list: Vec<Value> = store.values().cloned().collect();
            json!({"jsonrpc": "2.0", "id": id, "result": {"tasks": list}})
        }
        "tasks/cancel" => rpc_error(
            &id,
            -32002,
            "tasks complete synchronously and cannot be cancelled",
        ),
        _ => rpc_error(&id, -32601, "method not found"),
    }
}

/// Run one `message/send`: find the data part naming a
/// tool, dispatch it, and complete the task with the
/// outcome (success or the tool's typed failure).
fn message_send(id: &Value, params: &Value, tasks: &TaskStore) -> Value {
    let parts = params
        .get("message")
        .and_then(|m| m.get("parts"))
        .and_then(Value::as_array);
    let Some(parts) = parts else {
        return rpc_error(id, -32602, "message/send requires message.parts");
    };
    let mut call: Option<(String, Value)> = None;
    for part in parts {
        if let Some(data) = part.get("data")
            && let Some(tool) = data.get("tool").and_then(Value::as_str)
        {
            let arguments = data.get("arguments").cloned().unwrap_or_else(|| json!({}));
            call = Some((tool.to_string(), arguments));
            break;
        }
    }
    let Some((tool, arguments)) = call else {
        return rpc_error(id, -32602, "no data part naming a `tool`");
    };
    let task_id = format!("task-{}", NEXT_TASK_ID.fetch_add(1, Ordering::SeqCst));
    let (state, data) = match dispatch::dispatch(&tool, &arguments) {
        Ok(payload) => ("completed", payload),
        Err(failure) => (
            "failed",
            json!({"error": {"code": failure.code, "message": failure.message}}),
        ),
    };
    let task = json!({
        "id": task_id,
        "status": {"state": state},
        "artifacts": [{
            "artifactId": format!("{task_id}-result"),
            "parts": [{"kind": "data", "data": data}]
        }]
    });
    {
        let mut store = tasks.lock().expect("task store poisoned");
        if store.len() >= TASKS_KEPT_MAX
            && let Some(oldest) = store.keys().next().cloned()
        {
            store.remove(&oldest);
        }
        store.insert(task_id, task.clone());
    }
    json!({"jsonrpc": "2.0", "id": id, "result": task})
}
