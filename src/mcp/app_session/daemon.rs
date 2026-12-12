//! Requests to the flutter tool's daemon protocol: hot reload and restart.

use super::*;

/// Send a daemon request and wait for its response.
pub(super) fn request(
    s: &mut AppSession,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let id = s.next_request;
    s.next_request += 1;
    let payload = json!([{ "id": id, "method": method, "params": params }]);
    writeln!(s.stdin, "{payload}")
        .and_then(|_| s.stdin.flush())
        .map_err(|e| format!("Could not talk to flutter run: {e}"))?;
    let started = Instant::now();
    loop {
        if let Some(resp) = lock(&s.shared).responses.remove(&id) {
            return Ok(resp);
        }
        if !alive(s) {
            return Err("flutter run exited".to_string());
        }
        if started.elapsed() > timeout {
            return Err(format!(
                "{method} got no answer within {}s",
                timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Hot reload (or restart) through the flutter tool, which recompiles the
/// changed sources first. `None` when no session is running.
pub fn hot_reload(project: Option<&Path>, full_restart: bool) -> Option<Result<Value, String>> {
    let mut all = sessions();
    let i = match select(&mut all, project) {
        Ok(Some(i)) => i,
        Ok(None) => return None,
        Err(e) => return Some(Err(e)),
    };
    let s = &mut all[i];
    if !alive(s) {
        return None;
    }
    let app_id = lock(&s.shared).app_id.clone()?;
    let cursor = lock(&s.shared).next_seq;
    let started = Instant::now();
    let params = json!({ "appId": app_id, "fullRestart": full_restart, "pause": false, "reason": "falcon-mcp" });
    let outcome = request(s, "app.restart", params, Duration::from_secs(120)).map(|resp| {
        let result = &resp["result"];
        let success = resp.get("error").is_none() && result["code"].as_i64().unwrap_or(0) == 0;
        let errors: Vec<String> = logs_since(&s.shared, cursor, true, 50)
            .into_iter()
            .map(|l| l.text)
            .collect();
        let raw = result["message"]
            .as_str()
            .or_else(|| resp["error"].as_str());
        let (message, hint) = reload_summary(full_restart, success, raw);
        let mut out = json!({
            "mode": if full_restart { "restart" } else { "reload" },
            "via": "flutter run",
            "success": success,
            "message": message,
            "elapsed_ms": started.elapsed().as_millis() as u64,
            "errors_since_reload": errors,
        });
        if let Some(hint) = hint {
            out["hint"] = json!(hint);
        }
        out
    });
    let (ok, message) = match &outcome {
        Ok(v) => (
            v["success"].as_bool().unwrap_or(false),
            v["message"].as_str().map(str::to_string),
        ),
        Err(e) => (false, Some(e.clone())),
    };
    s.last_reload = Some(LastReload {
        ok,
        full_restart,
        at: Instant::now(),
        message: message.filter(|m| !m.trim().is_empty()),
        cursor,
    });
    Some(outcome)
}

/// The message to report for a reload, and a hint when the result needs one.
/// The flutter tool sends an empty message for a successful restart, and
/// "Reloaded 0 of N libraries" both when nothing changed and when an edit
/// was not picked up, so say which to check.
pub(super) fn reload_summary(
    full_restart: bool,
    success: bool,
    raw: Option<&str>,
) -> (Option<String>, Option<&'static str>) {
    let raw = raw.map(str::trim).filter(|m| !m.is_empty());
    let message = match raw {
        Some(m) => Some(m.to_string()),
        None if success && full_restart => Some("Hot restart done; app state was reset".into()),
        None if success => Some("Hot reload done".into()),
        None => None,
    };
    let unchanged = raw
        .is_some_and(|m| m.starts_with("Reloaded 0 of") || m.starts_with("Reloaded 0 libraries"));
    let hint = unchanged.then_some(
        "No Dart library changed since the last reload. If you edited code, check the file is saved and belongs to this app's `path`; edits made while run_app was still building are already in the running app.",
    );
    (message, hint)
}
