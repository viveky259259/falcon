//! Collectors that query the VM Service and build each tool report.

use super::*;

pub async fn collect_memory_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
) -> Result<MemoryToolReport> {
    collect_memory_report_with(client, vm_service_uri, false).await
}

/// [`collect_memory_report`], optionally running a full garbage collection
/// first. Without it, the heap includes garbage not yet collected, so a
/// growing heap may not be a leak; with it, what remains is still reachable.
pub async fn collect_memory_report_with(
    client: &VmServiceClient,
    vm_service_uri: &str,
    gc: bool,
) -> Result<MemoryToolReport> {
    // The GC runs inside getAllocationProfile, so read the heap after it.
    let allocation_profile = if gc {
        client.get_allocation_profile_after_gc().await?
    } else {
        client.get_allocation_profile().await.unwrap_or(Value::Null)
    };
    let memory = client.get_memory_usage().await?;
    let process_memory = client
        .get_process_memory_usage()
        .await
        .unwrap_or(Value::Null);

    Ok(MemoryToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        heap_usage_mb: memory.heap_usage_mb(),
        heap_capacity_mb: memory.heap_capacity_mb(),
        external_usage_mb: memory.external_usage_mb(),
        after_gc: gc,
        top_process_buckets: extract_process_buckets(
            &process_memory,
            DEFAULT_TOP_PROCESS_BUCKETS_LIMIT,
        ),
        top_allocations: extract_allocations(&allocation_profile, DEFAULT_TOP_ALLOCATIONS_LIMIT),
    })
}

pub async fn collect_network_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
) -> Result<NetworkToolReport> {
    let _ = client.enable_http_timeline_logging(true).await;
    let _ = client.enable_socket_profiling(true).await;
    let _ = client.clear_http_profile().await;
    let _ = client.clear_socket_profile().await;

    tokio::time::sleep(duration).await;

    let http_profile = client.get_http_timeline().await.unwrap_or(Value::Null);
    let socket_profile = client.get_socket_profile().await.unwrap_or(Value::Null);
    let network_summary = summarize_network(&http_profile, &socket_profile);

    Ok(NetworkToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        total_requests: network_summary.total_requests,
        failed_requests: network_summary.failed_requests,
        total_bytes_received: network_summary.total_bytes_received,
        max_latency_ms: network_summary.max_latency_ms,
        socket_count: network_summary.socket_count,
        total_socket_read_bytes: network_summary.total_socket_read_bytes,
        total_socket_write_bytes: network_summary.total_socket_write_bytes,
        requests: network_summary.requests,
        sockets: network_summary.sockets,
    })
}

pub async fn collect_performance_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
) -> Result<PerformanceToolReport> {
    let _ = client
        .set_vm_timeline_flags(&["Compiler", "Dart", "Embedder", "GC", "Isolate", "VM"])
        .await;
    let _ = client.clear_vm_timeline().await;
    // Drop frames from before the window; `None` if the stream is unavailable.
    let frames_stream = client.take_frame_timings().await.is_ok();
    let start = client.get_vm_timeline_micros().await?;
    tokio::time::sleep(duration).await;
    let end = client.get_vm_timeline_micros().await?;
    let frames = if frames_stream {
        client
            .take_frame_timings()
            .await
            .ok()
            .map(|timings| summarize_flutter_frames(&timings, PERFORMANCE_JANK_MS))
    } else {
        None
    };
    let timeline = client
        .get_vm_timeline_range(start, end.saturating_sub(start))
        .await
        .unwrap_or(Value::Null);

    let performance_summary = summarize_performance(&timeline);

    Ok(PerformanceToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        timeline_event_count: performance_summary.timeline_event_count,
        top_event_counts: performance_summary.top_event_counts,
        top_duration_events: performance_summary.top_duration_events,
        frames,
    })
}

pub async fn collect_profiler_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
) -> Result<ProfilerToolReport> {
    let _ = client.set_flag("profiler", "true").await;
    let _ = client.set_flag("profile_period", "250").await;
    let _ = client.clear_cpu_samples().await;
    tokio::time::sleep(duration).await;
    let cpu_samples = client.get_cpu_samples().await?;
    let cpu_summary = summarize_cpu_samples(&cpu_samples);

    Ok(ProfilerToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        sample_count: cpu_summary.sample_count,
        sample_period_micros: cpu_summary.sample_period_micros,
        max_stack_depth: cpu_summary.max_stack_depth,
        hot_functions: cpu_summary.hot_functions,
    })
}

pub async fn collect_debugger_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    action: Option<DebuggerAction>,
) -> Result<DebuggerToolReport> {
    if let Some(action) = action {
        match action {
            DebuggerAction::Pause => {
                let _ = client.pause().await;
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            DebuggerAction::Resume => {
                let _ = client.resume(None).await;
            }
            DebuggerAction::StepOver => {
                let _ = client.resume(Some("Over")).await;
            }
            DebuggerAction::StepIn => {
                let _ = client.resume(Some("Into")).await;
            }
            DebuggerAction::StepOut => {
                let _ = client.resume(Some("Out")).await;
            }
        }
    }

    let isolate = client.get_isolate().await?;
    let paused = isolate["pauseEvent"]["kind"]
        .as_str()
        .map(|kind| kind != "Resume")
        .unwrap_or(false);
    let stack = if paused {
        client.get_stack(Some(DEFAULT_STACK_FRAME_LIMIT)).await.ok()
    } else {
        None
    };
    let debugger_summary = summarize_debugger(&isolate, stack.as_ref());

    Ok(DebuggerToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        isolate_name: debugger_summary.isolate_name,
        is_system_isolate: debugger_summary.is_system_isolate,
        pause_event_kind: debugger_summary.pause_event_kind,
        exception_pause_mode: debugger_summary.exception_pause_mode,
        frame_count: debugger_summary.frame_count,
        frames: debugger_summary.frames,
    })
}

/// Rebuild counts over `window`. Tracking starts on the first request, so the
/// window is what gets measured; an idle app rebuilds nothing.
pub async fn collect_rebuilds_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    window: Duration,
) -> Result<RebuildsToolReport> {
    let _ = client.get_rebuild_counts().await;
    tokio::time::sleep(window).await;
    let raw = client.get_rebuild_counts().await.unwrap_or(Value::Null);
    let summary = summarize_rebuilds(&raw);
    Ok(RebuildsToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        total_widgets: summary.total_widgets,
        total_rebuilds: summary.total_rebuilds,
        top_widgets: summary.top_widgets,
        stats_enabled: summary.stats_enabled,
    })
}

pub async fn collect_inspector_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
) -> Result<InspectorToolReport> {
    let tree = client.get_root_widget_tree().await.unwrap_or(Value::Null);
    let selected = client.get_selected_widget().await.unwrap_or(Value::Null);
    client.dispose_inspector_group().await;
    let rebuilds = client.get_rebuild_counts().await.unwrap_or(Value::Null);

    let tree_summary = summarize_inspector_tree(&tree);
    let selected_summary = summarize_inspector_node(&selected);
    let rebuild_summary = summarize_rebuilds(&rebuilds);

    Ok(InspectorToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        total_nodes: tree_summary.total_nodes,
        max_depth: tree_summary.max_depth,
        root: tree_summary.root,
        top_widgets: tree_summary.top_widgets,
        top_rebuilders: rebuild_summary.top_widgets,
        selected: selected_summary,
    })
}

pub async fn collect_reload_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    mode: ReloadMode,
) -> Result<ReloadToolReport> {
    let start = std::time::Instant::now();
    let service = match mode {
        ReloadMode::HotReload => "reloadSources",
        ReloadMode::HotRestart => "hotRestart",
    };
    let mut report = ReloadToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        mode: match mode {
            ReloadMode::HotReload => "reload".into(),
            ReloadMode::HotRestart => "restart".into(),
        },
        success: false,
        reason: None,
        reloaded_libraries: None,
        elapsed_ms: 0,
        reassembled: false,
        via: "flutter run".into(),
    };

    // `flutter run` registers `sN.reloadSources` / `sN.hotRestart`, which
    // recompile edited sources before reloading. Prefer them when present.
    if let Some(method) = client.registered_service(service).await {
        let params = serde_json::json!({ "isolateId": client.isolate_id, "pause": false });
        match client
            .call_service(&method, params, Duration::from_secs(120))
            .await
        {
            Ok(resp) => {
                report.success = resp["type"].as_str() == Some("Success")
                    || resp["success"].as_bool().unwrap_or(false);
                report.reassembled = report.success;
                if !report.success {
                    report.reason = Some(resp.to_string());
                }
            }
            Err(e) => report.reason = Some(format!("{e:#}")),
        }
        report.elapsed_ms = start.elapsed().as_millis();
        return Ok(report);
    }

    report.via = "vm service".into();
    if let ReloadMode::HotRestart = mode {
        report.reason = Some(
            "Hot restart needs the `flutter run` session that launched the app; \
             none is attached to this VM Service."
                .into(),
        );
        report.elapsed_ms = start.elapsed().as_millis();
        return Ok(report);
    }
    let resp = client.reload_sources(false, false).await?;
    report.success = resp["success"].as_bool().unwrap_or(false);
    report.reason = resp["notices"]
        .as_array()
        .and_then(|n| n.first())
        .and_then(|n| n["message"].as_str())
        .map(|s| s.to_string())
        .or_else(|| resp["reason"].as_str().map(|s| s.to_string()));
    if !report.success {
        if let Some(reason) = report.reason.as_mut() {
            reason.push_str(
                " (the VM can't recompile sources itself; start the app with `flutter run` \
                 and attach to that session for hot reload)",
            );
        }
    }
    report.reloaded_libraries = resp["details"]["loadedLibraryCount"]
        .as_u64()
        .or_else(|| resp["loadedLibraryCount"].as_u64());
    if report.success && client.flutter_reassemble().await.is_ok() {
        report.reassembled = true;
    }
    report.elapsed_ms = start.elapsed().as_millis();
    Ok(report)
}

pub async fn collect_logging_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
) -> Result<LoggingToolReport> {
    let events = client
        .collect_stream_events(
            &["Stdout", "Stderr", "Logging", "GC", "Extension", "Timer"],
            duration,
            DEFAULT_LOG_EVENT_LIMIT,
            |_| true,
        )
        .await?;
    let logging_summary = summarize_logging(&events);

    Ok(LoggingToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        total_events: logging_summary.total_events,
        stream_counts: logging_summary.stream_counts,
        entries: logging_summary.entries,
    })
}
