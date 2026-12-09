//! The checks that leave the process: `flutter --version`, `flutter devices`
//! and the VM Service. Parsing is split out so it can be tested on fake
//! output.

use serde::Deserialize;
use serde_json::Value;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{AppInfo, Device, DevicesInfo, SdkInfo, Status};
use crate::runtime::connection::VmServiceClient;
use crate::runtime::verify::process::{capture, Capture};

/// How long to listen for the Extension history the VM replays on subscribe.
const HISTORY_WINDOW: Duration = Duration::from_millis(600);
const HISTORY_EVENT_LIMIT: usize = 20_000;

pub(super) async fn sdk(cwd: &Path, timeout: Duration) -> SdkInfo {
    let args = ["--version".to_string(), "--machine".to_string()];
    match run_flutter(&args, cwd, timeout).await {
        Ok(stdout) => match parse_sdk_version(&stdout) {
            Some((version, channel)) => SdkInfo {
                status: Status::Ok,
                version: Some(version),
                channel,
                reason: None,
            },
            None => sdk_unknown("could not read `flutter --version --machine` output"),
        },
        Err(Failure::NotFound) => SdkInfo {
            status: Status::Missing,
            version: None,
            channel: None,
            reason: Some("`flutter` is not on PATH".into()),
        },
        Err(Failure::Other(reason)) => sdk_unknown(&reason),
    }
}

pub(super) fn sdk_unknown(reason: &str) -> SdkInfo {
    SdkInfo {
        status: Status::Unknown,
        version: None,
        channel: None,
        reason: Some(reason.to_string()),
    }
}

pub(super) async fn devices(cwd: &Path, timeout: Duration) -> DevicesInfo {
    let args: Vec<String> = ["devices", "--machine", "--device-timeout", "1"]
        .map(String::from)
        .to_vec();
    match run_flutter(&args, cwd, timeout).await {
        Ok(stdout) => match parse_devices(&stdout) {
            Ok((available, unsupported)) => DevicesInfo {
                status: Status::Ok,
                available,
                unsupported,
                reason: None,
            },
            Err(e) => devices_unknown(&e),
        },
        Err(Failure::NotFound) => DevicesInfo {
            status: Status::Missing,
            available: Vec::new(),
            unsupported: 0,
            reason: Some("`flutter` is not on PATH".into()),
        },
        Err(Failure::Other(reason)) => devices_unknown(&reason),
    }
}

pub(super) fn devices_unknown(reason: &str) -> DevicesInfo {
    DevicesInfo {
        status: Status::Unknown,
        available: Vec::new(),
        unsupported: 0,
        reason: Some(reason.to_string()),
    }
}

pub(super) fn devices_skipped() -> DevicesInfo {
    DevicesInfo {
        status: Status::Skipped,
        available: Vec::new(),
        unsupported: 0,
        reason: None,
    }
}

enum Failure {
    NotFound,
    Other(String),
}

/// Run `flutter <args>` under `timeout` and return its stdout.
async fn run_flutter(args: &[String], cwd: &Path, timeout: Duration) -> Result<String, Failure> {
    let what = format!("flutter {}", args[0]);
    let c: Capture = capture(Path::new("flutter"), args, cwd, timeout, 1024 * 1024)
        .await
        .map_err(|e| {
            let not_found = e.chain().any(|c| {
                c.downcast_ref::<std::io::Error>()
                    .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
            });
            if not_found {
                Failure::NotFound
            } else {
                Failure::Other(format!("`{what}` failed: {e:#}"))
            }
        })?;
    if c.timed_out {
        return Err(Failure::Other(format!(
            "`{what}` did not answer within {}s",
            timeout.as_secs()
        )));
    }
    if let Some(e) = c.error {
        return Err(Failure::Other(format!("`{what}` failed: {e}")));
    }
    if c.exit_code != Some(0) {
        let stderr = String::from_utf8_lossy(&c.stderr);
        let first = stderr.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        return Err(Failure::Other(format!(
            "`{what}` exited with {:?}{}{}",
            c.exit_code,
            if first.is_empty() { "" } else { ": " },
            clip(first, 160)
        )));
    }
    Ok(String::from_utf8_lossy(&c.stdout).into_owned())
}

/// `(version, channel)` from `flutter --version --machine`. Flutter can print
/// progress lines (e.g. a Dart SDK download) before the JSON.
pub fn parse_sdk_version(stdout: &str) -> Option<(String, Option<String>)> {
    let json: Value = serde_json::from_str(&stdout[stdout.find('{')?..]).ok()?;
    let version = json["frameworkVersion"]
        .as_str()
        .or_else(|| json["flutterVersion"].as_str())?
        .to_string();
    let channel = json["channel"].as_str().map(str::to_string);
    Some((version, channel))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDevice {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default = "yes")]
    is_supported: bool,
    #[serde(default)]
    target_platform: String,
    #[serde(default)]
    emulator: bool,
}

fn yes() -> bool {
    true
}

/// Supported devices and the number of unsupported ones, from
/// `flutter devices --machine`.
pub fn parse_devices(stdout: &str) -> Result<(Vec<Device>, usize), String> {
    let start = stdout
        .find('[')
        .ok_or("`flutter devices --machine` printed no device list")?;
    let raw: Vec<RawDevice> = serde_json::from_str(&stdout[start..])
        .map_err(|e| format!("could not read `flutter devices --machine` output: {e}"))?;
    let unsupported = raw.iter().filter(|d| !d.is_supported).count();
    let available = raw
        .into_iter()
        .filter(|d| d.is_supported)
        .map(|d| Device {
            id: d.id,
            name: d.name,
            platform: d.target_platform,
            emulator: d.emulator,
        })
        .collect();
    Ok((available, unsupported))
}

/// Connect to the VM Service and read isolate state, route and last frame.
pub(super) async fn vm(uri: &str, timeout: Duration) -> AppInfo {
    let outcome = tokio::time::timeout(timeout, async {
        let client = VmServiceClient::connect(uri).await?;
        let isolate = client.get_isolate().await?;
        let events = client
            .collect_stream_events(&["Extension"], HISTORY_WINDOW, HISTORY_EVENT_LIMIT, |_| {
                true
            })
            .await
            .unwrap_or_default();
        anyhow::Ok((isolate, events))
    })
    .await;
    match outcome {
        Ok(Ok((isolate, events))) => {
            let (route, last_frame_ms) = summarize_vm_events(&events);
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or_default();
            AppInfo {
                vm_service: Status::Ok,
                route,
                isolate: Some(isolate_state(&isolate)),
                last_frame_secs_ago: last_frame_ms.map(|t| ((now_ms - t).max(0) / 1000) as u64),
                reason: None,
            }
        }
        Ok(Err(e)) => AppInfo::unknown(format!("VM Service unreachable: {}", clip_err(&e))),
        Err(_) => AppInfo::unknown(format!(
            "VM Service did not answer within {}s",
            timeout.as_secs()
        )),
    }
}

fn clip_err(e: &anyhow::Error) -> String {
    clip(&format!("{e:#}"), 200)
}

/// `running`, or `paused (<kind>)` from a `getIsolate` response.
pub(super) fn isolate_state(isolate: &Value) -> String {
    match isolate["pauseEvent"]["kind"].as_str() {
        None | Some("Resume") | Some("None") => "running".to_string(),
        Some(kind) => format!("paused ({kind})"),
    }
}

/// The latest route and the timestamp (ms since epoch) of the latest frame
/// in the Extension stream history the VM replays to a new subscriber.
pub fn summarize_vm_events(events: &[Value]) -> (Option<String>, Option<i64>) {
    let mut route: Option<(i64, String)> = None;
    let mut last_frame: Option<i64> = None;
    for (i, event) in events.iter().enumerate() {
        // Events without a timestamp sort by arrival order.
        let at = event["event"]["timestamp"].as_i64().unwrap_or(i as i64);
        if crate::runtime::vm_events::extension_kind(event) == Some("Flutter.Frame") {
            last_frame = Some(last_frame.map_or(at, |t| t.max(at)));
        } else if let Some(r) = crate::runtime::tools::parse_route_event(event)
            .and_then(|e| e.route)
            .filter(|r| !r.is_empty())
        {
            if route.as_ref().is_none_or(|(t, _)| at >= *t) {
                route = Some((at, r));
            }
        }
    }
    let frame_ms = last_frame.filter(|t| *t > 1_000_000_000_000);
    (route.map(|(_, r)| r), frame_ms)
}

pub fn clip(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{cut}…")
}
