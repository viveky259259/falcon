//! Turn a preflight report into the concrete actions an agent should take.

use std::path::Path;

use super::{Device, PreflightReport, PubGet, SessionState, Status};

/// Concrete next actions, most blocking first.
pub fn next_steps(r: &PreflightReport, path: &Path) -> Vec<String> {
    let p = json_str(&path.display().to_string());
    let mut steps = Vec::new();
    let sdk_missing = r.sdk.status == Status::Missing;
    if sdk_missing {
        steps.push(format!(
            "Flutter SDK not found on PATH: call doctor {{\"path\": {p}}} to diagnose and install it."
        ));
    }
    let project_ok = project_steps(r, &p, &mut steps);
    match r.session.state {
        SessionState::Running | SessionState::Attached => app_steps(r, path, &mut steps),
        SessionState::Exited => steps.push(
            "The app started by run_app has exited: call logs {\"errors_only\": true} for the reason, then run_app again."
                .into(),
        ),
        SessionState::None if !sdk_missing && project_ok => start_step(r, &p, &mut steps),
        SessionState::None => {}
    }
    steps
}

/// Push project problems; true when the project can be run.
fn project_steps(r: &PreflightReport, p: &str, steps: &mut Vec<String>) -> bool {
    let project = &r.project;
    match project.status {
        Status::Missing => {
            steps.push(format!(
                "No pubspec.yaml in {p}: pass the Flutter project directory as `path`."
            ));
            return false;
        }
        Status::Unknown => {
            steps.push(format!(
                "Could not read the project ({}): check pubspec.yaml.",
                project.reason.as_deref().unwrap_or("unknown error")
            ));
            return false;
        }
        _ => {}
    }
    if project.flutter_app == Some(false) {
        steps.push(format!(
            "{p} is a Dart package, not a Flutter app: run_app needs a Flutter project."
        ));
        return false;
    }
    let running = r.session.state == SessionState::Running;
    match project.pub_get {
        Some(PubGet::Missing) => steps.push(format!(
            "Dependencies not fetched (.dart_tool missing): run `flutter pub get` in {p}, or let run_app fetch them (slower first start)."
        )),
        Some(PubGet::Stale) if running => steps.push(
            "pubspec.yaml changed since the last `flutter pub get`: run it, then stop_app and run_app (hot reload cannot load new packages)."
                .into(),
        ),
        Some(PubGet::Stale) => steps.push(format!(
            "pubspec.yaml changed since the last `flutter pub get`: run it in {p}, or let run_app do it."
        )),
        _ => {}
    }
    true
}

fn app_steps(r: &PreflightReport, path: &Path, steps: &mut Vec<String>) {
    let s = &r.session;
    if let Some(project) = s.project.as_deref() {
        if !same_dir(Path::new(project), path) {
            steps.push(format!(
                "run_app is running {}, not {}: call stop_app before starting this project.",
                project,
                path.display()
            ));
        }
    }
    if r.app.vm_service == Status::Unknown {
        let reason = r.app.reason.as_deref().unwrap_or("no answer");
        steps.push(if s.state == SessionState::Attached {
            format!("The VM Service at `attach` is unreachable ({reason}): check the URI printed by `flutter run`, or call run_app.")
        } else {
            format!("The app's VM Service is unreachable ({reason}): call stop_app, then run_app.")
        });
        return;
    }
    if let Some(reload) = s.last_reload.as_ref().filter(|l| !l.ok) {
        steps.push(format!(
            "The last {} failed{}: fix the error, then reload again.",
            reload.mode,
            reload
                .message
                .as_deref()
                .map(|m| format!(" ({m})"))
                .unwrap_or_default()
        ));
    }
    if r.app.is_paused() {
        steps.push(format!(
            "The app is {}: call logs {{\"errors_only\": true}}, fix the cause and reload; if it stays paused, stop_app and run_app.",
            r.app.isolate.as_deref().unwrap_or("paused")
        ));
    }
    if let Some(n) = s.recent_errors.filter(|n| *n > 0) {
        let since = if s.last_reload.is_some() {
            "the last reload"
        } else {
            "start"
        };
        steps.push(format!(
            "{n} error{} logged since {since}: call logs {{\"errors_only\": true, \"since\": {}}} to read {}.",
            if n == 1 { "" } else { "s" },
            s.errors_since.unwrap_or(0),
            if n == 1 { "it" } else { "them" }
        ));
    }
    if r.ready {
        let device = s
            .device
            .as_deref()
            .map(|d| format!(" on {d}"))
            .unwrap_or_default();
        let route = r
            .app
            .route
            .as_deref()
            .map(|route| format!(" at route {route}"))
            .unwrap_or_default();
        steps.push(format!(
            "App running{device}{route}: call widget_tree to read the screen (screenshot only when you need pixels)."
        ));
    }
}

fn start_step(r: &PreflightReport, p: &str, steps: &mut Vec<String>) {
    let d = &r.devices;
    match d.status {
        Status::Ok if d.available.is_empty() => steps.push(no_device_step()),
        Status::Ok => {
            let ranked = ranked(&d.available);
            let best = json_str(&ranked[0].id);
            let others: Vec<&str> = ranked[1..].iter().take(3).map(|d| d.id.as_str()).collect();
            let also = if others.is_empty() {
                String::new()
            } else {
                format!(" (also available: {})", others.join(", "))
            };
            steps.push(format!(
                "App not running: call run_app {{\"path\": {p}, \"device\": {best}}}{also}."
            ));
        }
        Status::Unknown => steps.push(format!(
            "App not running: call run_app {{\"path\": {p}}} (device list unavailable: {}).",
            d.reason.as_deref().unwrap_or("unknown")
        )),
        _ => steps.push(format!("App not running: call run_app {{\"path\": {p}}}.")),
    }
}

fn no_device_step() -> String {
    let simulator = if cfg!(target_os = "macos") {
        "start an iOS simulator with `open -a Simulator`, or "
    } else {
        ""
    };
    format!(
        "No device available: {simulator}start an Android emulator with `flutter emulators --launch <id>` (ids from `flutter emulators`), or call run_app with \"device\": \"flutter-tester\" for a headless run."
    )
}

/// Devices in the order an agent should prefer them: simulators and
/// emulators, then phones, desktop, and the browser last.
fn ranked(devices: &[Device]) -> Vec<&Device> {
    let rank = |d: &Device| {
        let mobile = d.platform.starts_with("android") || d.platform == "ios";
        match (mobile, d.emulator) {
            (true, true) => 0,
            (true, false) => 1,
            _ if d.platform.starts_with("web") => 3,
            _ => 2,
        }
    };
    let mut out: Vec<&Device> = devices.iter().collect();
    out.sort_by_key(|d| rank(d));
    out
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn json_str(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}
