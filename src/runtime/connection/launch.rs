//! Starting `flutter run` and turning the URIs it prints into VM service URLs.

use super::*;

/// Launch `flutter run` in the given project directory and return the
/// Observatory / VM Service URI once it becomes available.
pub async fn launch_flutter_run(project_path: &Path) -> Result<String> {
    if !project_path.is_dir() {
        bail!(
            "Flutter project directory does not exist: {}",
            project_path.display()
        );
    }

    let mut child = Command::new(crate::program::flutter())
        .args(flutter_run_args())
        .current_dir(project_path)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("Failed to launch `flutter run`. Is Flutter on PATH?")?;

    let stdout = child.stdout.take().context("No stdout from flutter run")?;
    let mut reader = BufReader::new(stdout).lines();
    // Drain stderr so a chatty build can't fill the pipe, and keep its tail
    // for the error message when flutter run fails before the app starts.
    let stderr_tail = child.stderr.take().map(|stderr| {
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut tail = Vec::new();
            while let Ok(Some(line)) = lines.next_line().await {
                push_tail(&mut tail, line);
            }
            tail
        })
    });

    let mut stdout_tail = Vec::new();
    let found = tokio::time::timeout(std::time::Duration::from_secs(120), async {
        while let Some(line) = reader.next_line().await? {
            if let Some(uri) = extract_vm_service_uri(&line) {
                return Ok::<_, anyhow::Error>(Some(uri));
            }
            push_tail(&mut stdout_tail, line);
        }
        Ok(None)
    })
    .await
    .context("Timed out waiting for flutter run to start (120s)")??;

    if let Some(uri) = found {
        return Ok(uri);
    }
    let mut output = stdout_tail;
    if let Some(task) = stderr_tail {
        output.extend(task.await.unwrap_or_default());
    }
    bail!("{}", launch_failure_message(&output))
}

/// Arguments for the `flutter run` launch. The VM Service port is left to
/// Flutter: `--observatory-port` no longer exists in current Flutter releases,
/// and port 0 (any free port) is already the default.
pub(super) fn flutter_run_args() -> Vec<&'static str> {
    vec!["run"]
}

pub(super) const LAUNCH_OUTPUT_TAIL_LINES: usize = 15;

pub(super) fn push_tail(tail: &mut Vec<String>, line: String) {
    if line.trim().is_empty() {
        return;
    }
    if tail.len() == LAUNCH_OUTPUT_TAIL_LINES {
        tail.remove(0);
    }
    tail.push(line);
}

pub(super) fn launch_failure_message(output: &[String]) -> String {
    let mut message = String::from("flutter run exited without printing a VM Service URI");
    if !output.is_empty() {
        message.push_str("; flutter output:\n");
        message.push_str(&output.join("\n"));
    }
    message
}

pub(super) fn extract_vm_service_uri(line: &str) -> Option<String> {
    [
        "http://127.0.0.1",
        "http://localhost",
        "https://127.0.0.1",
        "https://localhost",
    ]
    .iter()
    .find_map(|prefix| {
        line.find(prefix).map(|idx| {
            line[idx..]
                .split_whitespace()
                .next()
                .unwrap_or(&line[idx..])
                .trim_end_matches('/')
                .to_string()
        })
    })
}

// ──────────────────────────────────────────────────────────────────────
// URI normalization
// ──────────────────────────────────────────────────────────────────────

pub(super) fn sanitize_input(input: &str) -> String {
    input
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .replace(r"\?", "?")
        .replace(r"\=", "=")
        .replace(r"\&", "&")
}

pub fn normalize_vm_service_uri(input: &str) -> Result<Url> {
    let mut value = sanitize_input(input);

    if let Ok(parsed) = Url::parse(&value) {
        if let Some(uri_value) = parsed
            .query_pairs()
            .find(|(key, _)| key == "uri")
            .map(|(_, value)| value.into_owned())
        {
            value = uri_value;
        }
    }

    if value.contains("%3A%2F%2F") || value.contains("%3a%2f%2f") {
        value = percent_decode_str(&value)
            .decode_utf8()
            .context("Failed to decode percent-encoded VM service URI")?
            .into_owned();
    }

    let mut uri =
        Url::parse(value.trim()).with_context(|| format!("Invalid VM Service URI: {value}"))?;
    uri.set_fragment(None);

    Ok(uri)
}

pub fn convert_to_websocket_url(service_protocol_url: &Url) -> Url {
    let mut url = service_protocol_url.clone();
    let secure = matches!(url.scheme(), "https" | "wss");
    let scheme = if secure { "wss" } else { "ws" };
    let path = if url.path().ends_with("/ws") {
        url.path().to_string()
    } else if url.path().ends_with('/') {
        format!("{}ws", url.path())
    } else {
        format!("{}/ws", url.path())
    };

    url.set_scheme(scheme).expect("valid websocket scheme");
    url.set_path(&path);
    url
}
