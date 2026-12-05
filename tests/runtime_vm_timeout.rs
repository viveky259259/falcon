//! Regression tests for VM service requests that never get a usable answer.
//!
//! `falcon x screenshot` and `falcon x journey` hung against a macOS debug app:
//! `_flutter.screenshot` failed under Impeller, and the inspector fallback's
//! widget-tree reply (180 JSON levels deep) was too deep for `serde_json`, so
//! it was dropped and the client waited forever. These tests run the client
//! against a fake VM service on a local websocket.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use falcon::runtime::connection::VmServiceClient;
use falcon::runtime::journey::{record_journey, JourneyConfig};
use falcon::runtime::tools::capture_screenshot_file;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

const ISOLATE: &str = "isolates/1";

/// How the fake VM service treats one request.
enum Reply {
    Result(Value),
    Error,
    /// Never answer.
    Never,
    /// Answer after a delay.
    Late(Duration, Value),
    /// Send this text as the answer, verbatim.
    Raw(String),
}

type Behaviour = Arc<dyn Fn(&str) -> Reply + Send + Sync>;

/// Start a fake VM service that answers the connect handshake (`getVersion`,
/// `getVM`, `getIsolate`) and treats every other method as `behaviour` says.
/// Returns its `ws://` URI.
async fn fake_vm_service(behaviour: impl Fn(&str) -> Reply + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let uri = format!("ws://{}/ws", listener.local_addr().unwrap());
    let behaviour: Behaviour = Arc::new(behaviour);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(serve(stream, behaviour.clone()));
        }
    });
    uri
}

async fn serve(stream: tokio::net::TcpStream, behaviour: Behaviour) {
    let Ok(ws) = tokio_tungstenite::accept_async(stream).await else {
        return;
    };
    let (mut sink, mut source) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(text) = rx.recv().await {
            if sink.send(Message::Text(text)).await.is_err() {
                break;
            }
        }
    });
    while let Some(Ok(message)) = source.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        let request: Value = serde_json::from_str(&text).unwrap();
        let id = request["id"].clone();
        let method = request["method"].as_str().unwrap_or_default().to_string();
        let reply = match method.as_str() {
            "getVersion" => Reply::Result(json!({"type": "Version", "major": 4, "minor": 21})),
            "getVM" => Reply::Result(json!({
                "type": "VM",
                "isolates": [{"type": "@Isolate", "id": ISOLATE, "name": "main"}],
            })),
            "getIsolate" => Reply::Result(json!({
                "type": "Isolate",
                "id": ISOLATE,
                "extensionRPCs": ["ext.flutter.inspector.getRootWidgetTree"],
            })),
            other => behaviour(other),
        };
        let answer = |result: Value| json!({"jsonrpc": "2.0", "id": id, "result": result});
        match reply {
            Reply::Result(result) => tx.send(answer(result).to_string()).unwrap(),
            Reply::Error => tx
                .send(
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {"code": -32601, "message": format!("no {method}")},
                    })
                    .to_string(),
                )
                .unwrap(),
            Reply::Never => {}
            Reply::Late(delay, result) => {
                let tx = tx.clone();
                let text = answer(result).to_string();
                tokio::spawn(async move {
                    tokio::time::sleep(delay).await;
                    let _ = tx.send(text);
                });
            }
            Reply::Raw(text) => tx.send(text.replace("\"ID\"", &id.to_string())).unwrap(),
        }
    }
}

/// An inspector summary tree with a `HomePage` at the bottom, `widgets` deep.
/// Each widget adds two JSON levels, as in a real inspector reply.
fn deep_widget_tree(widgets: usize) -> Value {
    let mut node =
        json!({"description": "HomePage", "widgetRuntimeType": "HomePage", "children": []});
    for i in (0..widgets).rev() {
        node = json!({
            "description": format!("Wrapper{i}"),
            "widgetRuntimeType": format!("Wrapper{i}"),
            "valueId": format!("inspector-{i}"),
            "children": [node],
        });
    }
    json!({"result": node})
}

/// A base64 PNG header for a `width` x `height` image: enough for the client,
/// which only reads the size.
fn tiny_png_base64(width: u32, height: u32) -> String {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&width.to_be_bytes());
    png.extend_from_slice(&height.to_be_bytes());
    png.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    STANDARD.encode(png)
}

/// Rasterizer RPC never answers; the inspector path works, with a widget tree
/// deeper than `serde_json`'s default limit. This is the app from the report.
fn impeller_app(method: &str) -> Reply {
    match method {
        "_flutter.screenshot" => Reply::Never,
        "ext.flutter.inspector.getRootWidgetTree" => Reply::Result(deep_widget_tree(120)),
        "ext.flutter.inspector.screenshot" => {
            Reply::Result(json!({"result": tiny_png_base64(800, 600)}))
        }
        _ => Reply::Error,
    }
}

async fn connect(uri: &str, timeout: Duration) -> VmServiceClient {
    VmServiceClient::connect_with_timeout(uri, timeout)
        .await
        .expect("fake VM service accepts the connection")
}

#[tokio::test]
async fn a_request_that_is_never_answered_times_out_naming_the_method() {
    let uri = fake_vm_service(|_| Reply::Never).await;
    let client = connect(&uri, Duration::from_millis(300)).await;

    let started = Instant::now();
    let err = client.capture_screenshot().await.unwrap_err();
    let message = format!("{err:#}");

    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
    assert!(
        message.contains("did not answer `_flutter.screenshot` within 300ms"),
        "{message}"
    );
}

#[tokio::test]
async fn a_widget_tree_deeper_than_serde_json_default_limit_is_read() {
    let uri = fake_vm_service(impeller_app).await;
    let client = connect(&uri, Duration::from_secs(5)).await;

    let tree = client.get_root_widget_tree().await.unwrap();

    assert_eq!(tree["result"]["description"], "Wrapper0");
}

#[tokio::test]
async fn a_reply_falcon_cannot_read_is_named_in_the_timeout() {
    // Deeper than the client will parse: it can't be matched to the request.
    let too_deep = format!(
        r#"{{"jsonrpc":"2.0","id":"ID","result":{}{}}}"#,
        "[".repeat(5_000),
        "]".repeat(5_000)
    );
    let uri = fake_vm_service(move |_| Reply::Raw(too_deep.clone())).await;
    let client = connect(&uri, Duration::from_millis(300)).await;

    let err = client.capture_inspector_screenshot().await.unwrap_err();
    let message = format!("{err:#}");

    assert!(message.contains("within 300ms"), "{message}");
    assert!(message.contains("could not read"), "{message}");
    assert!(message.contains("levels deep"), "{message}");
}

#[tokio::test]
async fn the_client_stays_usable_after_a_timeout_and_a_late_answer() {
    let uri = fake_vm_service(|method| match method {
        "_flutter.screenshot" => {
            Reply::Late(Duration::from_millis(400), json!({"screenshot": "late"}))
        }
        "getMemoryUsage" => Reply::Result(json!({"heapUsage": 1_048_576})),
        _ => Reply::Error,
    })
    .await;
    let client = connect(&uri, Duration::from_millis(200)).await;

    assert!(client.capture_screenshot().await.is_err());
    tokio::time::sleep(Duration::from_millis(400)).await;
    let memory = client.get_memory_usage().await.unwrap();

    assert_eq!(memory.heap_usage_bytes, 1_048_576);
}

#[tokio::test]
async fn connecting_to_a_server_that_never_completes_the_handshake_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let uri = format!("ws://{}/ws", listener.local_addr().unwrap());
    let _hold = tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            open.push(stream);
        }
    });

    let started = Instant::now();
    let result = VmServiceClient::connect_with_timeout(&uri, Duration::from_millis(300)).await;
    let message = format!("{:#}", result.err().expect("connect fails"));

    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
    assert!(
        message.contains("did not accept a connection within 300ms"),
        "{message}"
    );
}

#[tokio::test]
async fn screenshot_falls_back_to_the_inspector_when_the_rasterizer_never_answers() {
    let uri = fake_vm_service(impeller_app).await;
    let client = connect(&uri, Duration::from_millis(500)).await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("shot.png");

    let started = Instant::now();
    let method = capture_screenshot_file(&client, &out, dir.path(), None)
        .await
        .unwrap();

    assert_eq!(method, "inspector");
    assert!(out.exists());
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "took {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn journey_records_a_step_when_the_rasterizer_never_answers() {
    let uri = fake_vm_service(impeller_app).await;
    let client = connect(&uri, Duration::from_millis(500)).await;
    let dir = tempfile::tempdir().unwrap();
    let config = JourneyConfig {
        project_path: dir.path().to_path_buf(),
        device: None,
        duration: Duration::from_secs(1),
        interval: Duration::from_secs(1),
        output_dir: dir.path().join("journey"),
        write_html: false,
    };

    let started = Instant::now();
    let report = record_journey(&client, &uri, &config).await.unwrap();

    assert!(
        started.elapsed() < Duration::from_secs(15),
        "took {:?}",
        started.elapsed()
    );
    assert_eq!(report.steps.len(), 1);
    assert_eq!(report.steps[0].screen_label, "HomePage");
    assert_eq!(
        report.steps[0].screenshot_file.as_deref(),
        Some("step_000.png")
    );
}
