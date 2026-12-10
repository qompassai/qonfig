//! The MCP surface: era guard + rmcp service over the
//! shared dispatch, served on stdio by `qonfig serve`.
//!
//! Plumbing shape: stdin lines are classified by the
//! era guard; frames it forwards are written into one
//! end of an in-memory duplex whose other end the rmcp
//! service reads; frames the guard answers itself and
//! frames the service emits share a single stdout
//! writer task, so response lines never interleave.

pub mod app;
pub mod guard;
pub mod server;

use std::sync::Arc;
use std::time::Duration;

use rmcp::ServiceExt;
use rmcp::transport::async_rw::AsyncRwTransport;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, mpsc};

use crate::error::QfgResult;

/// Duplex buffer between the era guard and the SDK
/// service. Config texts can ride in `tools/call`
/// arguments; the SDK consumes incrementally, so this
/// only needs to cover response bursts.
const DUPLEX_BUFFER_BYTES: usize = 1024 * 1024;

/// Serve MCP on stdio until stdin closes.
pub async fn run() -> QfgResult<()> {
    let handler = server::QonfigServer::new();
    let (service_io, guard_io) = tokio::io::duplex(DUPLEX_BUFFER_BYTES);
    let (service_read, service_write) = tokio::io::split(service_io);
    let serve = tokio::spawn(async move {
        let transport = AsyncRwTransport::new_server(service_read, service_write);
        match handler.serve(transport).await {
            Ok(running) => {
                let _ = running.waiting().await;
            }
            // The client closed before selecting a
            // lifecycle (a probe, a spawn check): bare
            // EOF is a clean end of session.
            Err(rmcp::service::ServerInitializeError::ConnectionClosed(_)) => {}
            Err(e) => eprintln!("qonfig: mcp service error: {e}"),
        }
    });

    // One writer task owns stdout; every outbound line,
    // from the guard or the service, flows through it.
    let (tx, mut rx) = mpsc::channel::<String>(128);
    let writer = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        while let Some(line) = rx.recv().await {
            if stdout.write_all(line.as_bytes()).await.is_err() {
                break;
            }
            if stdout.write_all(b"\n").await.is_err() {
                break;
            }
            let _ = stdout.flush().await;
        }
    });

    // Service output pump: duplex read half → writer.
    let (read_half, write_half) = tokio::io::split(guard_io);
    let tx_service = tx.clone();
    let mut pump = tokio::spawn(async move {
        let mut lines = BufReader::new(read_half).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx_service.send(line).await.is_err() {
                break;
            }
        }
    });

    // Guard loop over stdin.
    let write_half = Arc::new(Mutex::new(write_half));
    let mut stdin_lines = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = stdin_lines.next_line().await {
        match guard::classify(line.as_bytes()) {
            guard::Action::Drop => {}
            guard::Action::Respond(frame) => {
                let _ = tx.send(frame.to_string()).await;
            }
            guard::Action::Forward(frame) => {
                let mut w = write_half.lock().await;
                if w.write_all(frame.to_string().as_bytes()).await.is_err() {
                    break;
                }
                if w.write_all(b"\n").await.is_err() {
                    break;
                }
                let _ = w.flush().await;
            }
        }
    }

    // stdin closed: drop the service's input so it can
    // finish; give the pump a bounded chance to drain a
    // response still in flight, then close out.
    drop(write_half);
    if tokio::time::timeout(Duration::from_secs(2), &mut pump)
        .await
        .is_err()
    {
        pump.abort();
    }
    drop(tx);
    let _ = tokio::time::timeout(Duration::from_secs(2), writer).await;
    serve.abort();
    Ok(())
}
