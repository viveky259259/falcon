//! Terminal rendering of a preflight report for `falcon preflight`.

use colored::Colorize;

use super::{PreflightReport, SessionState, Status};

pub fn render_text(r: &PreflightReport) -> String {
    let mut out = Vec::new();
    let head = if r.ready {
        "ready".green().bold()
    } else {
        "not ready".yellow().bold()
    };
    out.push(format!("Preflight: {head} ({} ms)", r.elapsed_ms));

    let sdk = match (&r.sdk.version, &r.sdk.channel) {
        (Some(v), Some(c)) => format!("{v} ({c})"),
        (Some(v), None) => v.clone(),
        _ => String::new(),
    };
    out.push(line(
        "Flutter SDK",
        r.sdk.status,
        &sdk,
        r.sdk.reason.as_deref(),
    ));

    let ids: Vec<String> = r
        .devices
        .available
        .iter()
        .map(|d| format!("{} ({})", d.id, d.platform))
        .collect();
    let devices = if r.devices.status == Status::Ok && ids.is_empty() {
        "none".to_string()
    } else {
        ids.join(", ")
    };
    out.push(line(
        "Devices",
        r.devices.status,
        &devices,
        r.devices.reason.as_deref(),
    ));

    let p = &r.project;
    let mut project = p.name.clone().unwrap_or_else(|| p.path.clone());
    if let Some(pub_get) = p.pub_get {
        project.push_str(&format!(
            ", pub get {}",
            format!("{pub_get:?}").to_lowercase()
        ));
    }
    out.push(line("Project", p.status, &project, p.reason.as_deref()));

    let s = &r.session;
    let session = match s.state {
        SessionState::None => "no run_app session".to_string(),
        SessionState::Attached => "attached by URI".to_string(),
        SessionState::Exited => "run_app session exited".to_string(),
        SessionState::Running => format!(
            "running{}{}",
            s.device
                .as_deref()
                .map(|d| format!(" on {d}"))
                .unwrap_or_default(),
            s.uptime_secs
                .map(|u| format!(" for {u}s"))
                .unwrap_or_default()
        ),
    };
    out.push(format!("  {:<12} {session}", "Session"));

    if r.app.vm_service != Status::Skipped {
        let mut app = Vec::new();
        if let Some(route) = &r.app.route {
            app.push(format!("route {route}"));
        }
        if let Some(isolate) = &r.app.isolate {
            app.push(isolate.clone());
        }
        if let Some(secs) = r.app.last_frame_secs_ago {
            app.push(format!("last frame {secs}s ago"));
        }
        out.push(line(
            "VM Service",
            r.app.vm_service,
            &app.join(", "),
            r.app.reason.as_deref(),
        ));
    }

    if !r.next_steps.is_empty() {
        out.push(String::new());
        out.push("Next steps".bold().to_string());
        for step in &r.next_steps {
            out.push(format!("  - {step}"));
        }
    }
    out.join("\n")
}

fn line(label: &str, status: Status, detail: &str, reason: Option<&str>) -> String {
    let mark = match status {
        Status::Ok => "ok".green(),
        Status::Missing => "missing".red(),
        Status::Unknown => "unknown".yellow(),
        Status::Skipped => "skipped".dimmed(),
    };
    let mut text = format!("  {label:<12} {mark}");
    if !detail.is_empty() {
        text.push_str(&format!("  {detail}"));
    }
    if let Some(reason) = reason {
        text.push_str(&format!("  ({reason})"));
    }
    text
}
