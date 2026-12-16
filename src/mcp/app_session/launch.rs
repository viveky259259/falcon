//! Starting `flutter run --machine`, waiting for it, and recording where it runs.

use super::*;

/// Start the app, or return the session already running for this project.
pub fn run_app(args: RunAppArgs) -> Result<Value, String> {
    let project = PathBuf::from(&args.path);
    if !project.join("pubspec.yaml").is_file() {
        return Err(format!("No pubspec.yaml in {}", project.display()));
    }
    let permissions = crate::runtime::native::permissions::validate(&args.permissions)?;
    let (runner, tools) = (
        crate::runtime::native::SystemRunner,
        crate::runtime::native::Tools::detect(),
    );
    let mut all = sessions();
    if let Some(i) = select(&mut all, Some(&project))? {
        if alive(&mut all[i]) {
            let mut status = status_json(&mut all[i]);
            status["already_running"] = json!(true);
            let device = lock(&all[i].shared)
                .device_id
                .clone()
                .or(all[i].device.clone());
            if let Some(report) = crate::mcp::app_permissions::after_launch(
                &project,
                device.as_deref(),
                &permissions,
                None,
                &runner,
                &tools,
            ) {
                status["permissions"] = report;
            }
            return Ok(status);
        }
        // A session can look stopped (app.stop, closed stdout) while its
        // `flutter run` is still alive; end it before starting another.
        let mut old = all.remove(i);
        let _ = old.child.kill();
        let _ = old.child.wait();
    }

    let pending = crate::mcp::app_permissions::before_launch(
        &project,
        args.device.as_deref(),
        &permissions,
        &runner,
        &tools,
    );

    let mut cmd = Command::new(crate::program::flutter());
    cmd.arg("run").arg("--machine").current_dir(&project);
    if let Some(device) = &args.device {
        cmd.arg("-d").arg(device);
        if device == "flutter-tester" {
            cmd.arg("--show-test-device");
        }
    }
    if let Some(target) = &args.target {
        cmd.arg("-t").arg(target);
    }
    if let Some(flavor) = &args.flavor {
        cmd.arg("--flavor").arg(flavor);
    }
    cmd.args(&args.extra_args);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not start `flutter run` (is Flutter on PATH?): {e}"))?;

    let shared = Arc::new(Mutex::new(Shared::default()));
    spawn_readers(&mut child, &shared);
    let stdin = child.stdin.take().ok_or("No stdin for flutter run")?;
    let mut s = AppSession {
        child,
        stdin,
        project,
        device: args.device.clone(),
        shared,
        next_request: 1,
        started_at: Instant::now(),
        last_reload: None,
    };

    let timeout = Duration::from_secs(args.timeout_secs.clamp(10, 1800));
    if let Err(e) = wait_until_started(&mut s, timeout) {
        let tail = tail_text(&s.shared, 25);
        let _ = s.child.kill();
        let _ = s.child.wait();
        return Err(format!("{e}\nLast output from flutter run:\n{tail}"));
    }
    print_framework_errors(&s.shared);
    let mut status = status_json(&mut s);
    let device = lock(&s.shared).device_id.clone().or(args.device.clone());
    if let Some(report) = crate::mcp::app_permissions::after_launch(
        &s.project,
        device.as_deref(),
        &permissions,
        pending,
        &runner,
        &tools,
    ) {
        status["permissions"] = report;
    }
    record_running_app(&s);
    all.push(s);
    Ok(status)
}

/// `flutter run --machine` turns on structured errors, which sends framework
/// exceptions to IDEs as VM Service events instead of printing them. Turn it
/// off so exceptions land in the app output that `logs` reads. Best effort.
pub(super) fn print_framework_errors(shared: &Mutex<Shared>) {
    let Some(uri) = lock(shared).ws_uri.clone() else {
        return;
    };
    let outcome = crate::mcp::runtime_tools::run_async("Enabling error output", 10, async {
        let client = crate::mcp::runtime_tools::connect(&uri).await?;
        client
            .call(
                "ext.flutter.inspector.structuredErrors",
                json!({ "isolateId": client.isolate_id, "enabled": "false" }),
            )
            .await
    });
    if let Err(e) = outcome {
        lock(shared).push(
            "falcon",
            false,
            format!("Could not switch on printed errors: {e}"),
        );
    }
}

/// Write `.falcon-data/runtime/app.json` for the session's project.
pub(super) fn record_running_app(s: &AppSession) {
    let shared = lock(&s.shared);
    let Some(uri) = shared.ws_uri.clone() else {
        return;
    };
    let app = crate::project_data::RunningApp {
        project: s
            .project
            .canonicalize()
            .unwrap_or_else(|_| s.project.clone())
            .display()
            .to_string(),
        device: s.device.clone(),
        vm_service_uri: uri,
        app_id: shared.app_id.clone(),
        server_pid: std::process::id(),
        started_at_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        falcon_version: env!("CARGO_PKG_VERSION").to_string(),
    };
    drop(shared);
    if let Err(e) = crate::project_data::write_running_app(&s.project, &app) {
        log::warn!(
            "could not record the running app in {}: {e}",
            s.project.display()
        );
    }
}

pub(super) fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

pub(super) fn wait_until_started(s: &mut AppSession, timeout: Duration) -> Result<(), String> {
    let started = Instant::now();
    let mut last_progress: Option<String> = None;
    loop {
        {
            let shared = lock(&s.shared);
            if shared.started && shared.ws_uri.is_some() {
                return Ok(());
            }
            if shared.stopped {
                return Err("flutter run stopped before the app started".to_string());
            }
            if shared.progress != last_progress {
                last_progress = shared.progress.clone();
                if let Some(msg) = &last_progress {
                    crate::mcp::progress::report(started.elapsed().as_secs_f64(), None, msg);
                }
            }
        }
        if let Ok(Some(status)) = s.child.try_wait() {
            return Err(format!(
                "flutter run exited with {status} before the app started"
            ));
        }
        if started.elapsed() > timeout {
            return Err(format!(
                "The app did not start within {}s",
                timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

pub(super) fn spawn_readers(child: &mut Child, shared: &Arc<Mutex<Shared>>) {
    if let Some(out) = child.stdout.take() {
        let shared = Arc::clone(shared);
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                handle_stdout_line(&mut lock(&shared), &line);
            }
            lock(&shared).stopped = true;
        });
    }
    if let Some(err) = child.stderr.take() {
        let shared = Arc::clone(shared);
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                lock(&shared).push("stderr", true, line);
            }
        });
    }
}
