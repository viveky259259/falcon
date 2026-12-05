//! CLI tests for runtime commands attached to a fake Dart VM service.
//!
//! The fake answers every RPC with an empty success result and, like DDS,
//! replays stream history before replying to `streamListen`.

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

fn spawn_fake_vm_service() -> String {
    spawn_fake_vm_service_with(false)
}

/// `paused` starts the isolate paused: like a real VM, it then never answers
/// service extensions (`ext.*`) until a `resume` call.
fn spawn_fake_vm_service_with(paused: bool) -> String {
    let paused = Arc::new(AtomicBool::new(paused));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap()).unwrap();
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve_connection(stream, Arc::clone(&paused)));
            }
        });
    });
    let addr = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    format!("ws://{addr}/ws")
}

async fn serve_connection(stream: tokio::net::TcpStream, paused: Arc<AtomicBool>) {
    let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else {
        return;
    };
    while let Some(Ok(Message::Text(text))) = ws.next().await {
        let Ok(request) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let method = request["method"].as_str().unwrap_or_default();
        if method.starts_with("ext.") && paused.load(Ordering::SeqCst) {
            continue;
        }
        let result = match method {
            "getVM" => json!({ "isolates": [{ "id": "isolates/1", "name": "main" }] }),
            "getIsolate" => {
                let kind = if paused.load(Ordering::SeqCst) {
                    "PauseInterrupted"
                } else {
                    "Resume"
                };
                json!({ "name": "main", "pauseEvent": { "kind": kind } })
            }
            "resume" => {
                paused.store(false, Ordering::SeqCst);
                json!({ "type": "Success" })
            }
            "streamListen" => {
                // Stale history, as DDS sends it to every new subscriber.
                let stream_id = request["params"]["streamId"].clone();
                for n in 0..300 {
                    let history = json!({
                        "jsonrpc": "2.0",
                        "method": "streamNotify",
                        "params": {
                            "streamId": stream_id,
                            "event": {
                                "kind": "WriteEvent",
                                "timestamp": n,
                                "bytes": "c3RhbGUgaGlzdG9yeQo="
                            }
                        }
                    });
                    if ws.send(Message::Text(history.to_string())).await.is_err() {
                        return;
                    }
                }
                json!({ "type": "Success" })
            }
            _ => json!({ "type": "Success" }),
        };
        let reply = json!({ "jsonrpc": "2.0", "id": request["id"], "result": result });
        if ws.send(Message::Text(reply.to_string())).await.is_err() {
            return;
        }
    }
}

fn falcon(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(args)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

#[test]
fn live_json_prints_only_json_on_stdout() {
    let uri = spawn_fake_vm_service();
    let output = falcon(&[
        "x",
        "live",
        "--attach",
        &uri,
        "--duration",
        "1",
        "--interval",
        "1",
        "--json",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "stdout: {stdout}\nstderr: {stderr}"
    );
    let report: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {stdout}"));
    assert_eq!(report["total_iterations"], 1);
    // The human-readable session log moved to stderr.
    assert!(stderr.contains("Live session summary"), "{stderr}");
}

#[test]
fn devtools_logging_ignores_replayed_stream_history() {
    let uri = spawn_fake_vm_service();
    let output = falcon(&[
        "x",
        "devtools",
        "logging",
        "--attach",
        &uri,
        "--duration",
        "1",
        "--json",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["total_events"], 0, "{stdout}");
}

#[test]
fn debugger_resume_works_on_a_paused_isolate() {
    let uri = spawn_fake_vm_service_with(true);
    let mut child = Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args([
            "x", "devtools", "debugger", "--attach", &uri, "--action", "resume", "--json",
        ])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            child.kill().unwrap();
            panic!("debugger --action resume hung on a paused isolate");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["pause_event_kind"], "Resume");
}

#[test]
fn journey_fails_when_output_directory_cannot_be_created() {
    let uri = spawn_fake_vm_service();
    let root = tempfile::tempdir().unwrap();
    let blocker = root.path().join("not-a-dir");
    std::fs::write(&blocker, "file").unwrap();
    let output_dir = blocker.join("journey");
    let output = falcon(&[
        "x",
        "journey",
        "--attach",
        &uri,
        "--duration",
        "1",
        "--output-dir",
        output_dir.to_str().unwrap(),
        "--no-html",
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("Failed to create journey output directory"),
        "{stderr}"
    );
}

#[test]
fn runtime_commands_report_missing_project_directory() {
    for command in [
        &["x", "devtools", "memory", "/nonexistent/falcon-app"][..],
        &["x", "trace", "/nonexistent/falcon-app", "-d", "1"][..],
        &["x", "run", "/nonexistent/falcon-app"][..],
    ] {
        let output = falcon(command);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{command:?}: {stderr}");
        assert!(
            stderr.contains("Flutter project directory does not exist"),
            "{command:?}: {stderr}"
        );
    }
}
