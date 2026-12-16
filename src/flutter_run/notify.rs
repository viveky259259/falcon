//! Console summary, OS notifications and the webhook.

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// Console summary
// ─────────────────────────────────────────────────────────────────────────────

/// Format the run summary as a string (pure helper; extracted for testability).
pub fn format_run_summary(report: &FlutterRunReport) -> String {
    let mut out = String::new();
    out.push('\n');
    if report.errors.is_empty() {
        out.push_str(&format!(
            "  {} Flutter run completed with {} errors\n",
            "✓".green().bold(),
            "no".green().bold()
        ));
    } else {
        out.push_str(&format!(
            "  {} Flutter run completed with {} error{}\n",
            "✗".red().bold(),
            report.errors.len().to_string().red().bold(),
            if report.errors.len() == 1 { "" } else { "s" }
        ));
        for err in &report.errors {
            out.push_str(&format!(
                "      {} {}\n",
                format!("[error_{}]", err.number).bright_yellow(),
                err.title.trim()
            ));
            out.push_str(&format!(
                "         → {}\n",
                err.md_path.display().to_string().bright_white()
            ));
        }
    }
    out.push('\n');
    out
}

pub fn print_run_summary(report: &FlutterRunReport) {
    eprint!("{}", format_run_summary(report));
}

// ─────────────────────────────────────────────────────────────────────────────
// OS notification
// ─────────────────────────────────────────────────────────────────────────────

/// Send a native desktop notification. Tries macOS → Linux → Windows in order.
/// Silently succeeds if no supported notifier is found.
// LCOV_EXCL_START — invokes OS-specific notifier subprocess (osascript/notify-send/powershell).
pub fn send_os_notification(title: &str, message: &str) {
    // macOS
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            message.replace('"', "'"),
            title.replace('"', "'")
        );
        let _ = Command::new("osascript")
            .args(["-e", &script])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    // Linux (notify-send)
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("notify-send")
            .args([title, message])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    // Windows (PowerShell toast)
    #[cfg(target_os = "windows")]
    {
        let ps_script = format!(
            r#"[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null;
$template = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02);
$template.GetElementsByTagName('text')[0].AppendChild($template.CreateTextNode('{}')) | Out-Null;
$template.GetElementsByTagName('text')[1].AppendChild($template.CreateTextNode('{}')) | Out-Null;
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Falcon').Show([Windows.UI.Notifications.ToastNotification]::new($template));"#,
            title.replace('\'', "`'"),
            message.replace('\'', "`'")
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_script])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}
// LCOV_EXCL_STOP

// ─────────────────────────────────────────────────────────────────────────────
// Webhook notification
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
pub(super) struct WebhookPayload<'a> {
    event: &'static str,
    project: String,
    error_count: usize,
    errors: Vec<WebhookError<'a>>,
}

#[derive(Serialize)]
pub(super) struct WebhookError<'a> {
    number: usize,
    title: &'a str,
    md_file: String,
}

// LCOV_EXCL_START — invokes curl subprocess; behavior verified manually.
pub(super) fn send_webhook(
    report: &FlutterRunReport,
    url: &str,
    project_path: &Path,
) -> Result<()> {
    let payload = WebhookPayload {
        event: "flutter_run_errors",
        project: project_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "unknown".into()),
        error_count: report.errors.len(),
        errors: report
            .errors
            .iter()
            .map(|e| WebhookError {
                number: e.number,
                title: &e.title,
                md_file: e.md_path.display().to_string(),
            })
            .collect(),
    };

    let json = serde_json::to_string(&payload)?;
    crate::ci::webhook_post::post_json(url, &json)
}
// LCOV_EXCL_STOP
