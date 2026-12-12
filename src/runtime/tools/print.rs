//! Terminal output for each tool report.

use super::*;

pub fn print_screenshot_report(report: &ScreenshotToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!(
        "{} {}",
        "Saved screenshot:".bright_cyan(),
        report.output_path.bright_white().bold()
    );
    println!(
        "{} {:.1} KB",
        "Size:".bright_cyan(),
        report.byte_count as f64 / 1024.0
    );
    println!("{} {}", "Capture method:".bright_cyan(), report.method);
}

pub fn print_memory_report(report: &MemoryToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!(
        "{} {:.2} MB",
        "Heap usage:".bright_cyan(),
        report.heap_usage_mb
    );
    println!(
        "{} {:.2} MB",
        "Heap capacity:".bright_cyan(),
        report.heap_capacity_mb
    );
    println!(
        "{} {:.2} MB",
        "External usage:".bright_cyan(),
        report.external_usage_mb
    );

    if !report.top_process_buckets.is_empty() {
        println!();
        println!("{}", "Top process memory buckets".bright_white().bold());
        for entry in &report.top_process_buckets {
            match &entry.description {
                Some(description) => {
                    println!(
                        "  - {}: {:.2} MB ({})",
                        entry.name, entry.size_mb, description
                    );
                }
                None => println!("  - {}: {:.2} MB", entry.name, entry.size_mb),
            }
        }
    }

    if !report.top_allocations.is_empty() {
        println!();
        println!("{}", "Top allocations".bright_white().bold());
        for entry in &report.top_allocations {
            println!(
                "  - {}: {:.2} MB current, {} instances",
                entry.class, entry.bytes_current_mb, entry.instances_current
            );
        }
    }
}

pub fn print_network_report(report: &NetworkToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Duration:".bright_cyan(), report.duration_secs);
    println!(
        "{} {}",
        "HTTP requests:".bright_cyan(),
        report.total_requests
    );
    println!(
        "{} {}",
        "Failed requests:".bright_cyan(),
        report.failed_requests
    );
    println!(
        "{} {}",
        "Socket entries:".bright_cyan(),
        report.socket_count
    );
    println!(
        "{} {} bytes",
        "Received bytes:".bright_cyan(),
        report.total_bytes_received
    );
    println!(
        "{} {} bytes",
        "Socket read bytes:".bright_cyan(),
        report.total_socket_read_bytes
    );
    println!(
        "{} {} bytes",
        "Socket write bytes:".bright_cyan(),
        report.total_socket_write_bytes
    );
    println!(
        "{} {:.2} ms",
        "Max latency:".bright_cyan(),
        report.max_latency_ms
    );
    if !report.requests.is_empty() {
        println!();
        println!("{}", "Slowest requests".bright_white().bold());
        for request in &report.requests {
            println!(
                "  - {} {} [{}] {:.2} ms",
                request.method.as_deref().unwrap_or("?"),
                request.uri.as_deref().unwrap_or("?"),
                request.status.unwrap_or(0),
                request.duration_ms.unwrap_or_default()
            );
        }
    }
    if !report.sockets.is_empty() {
        println!();
        println!("{}", "Busiest sockets".bright_white().bold());
        for socket in &report.sockets {
            println!(
                "  - {}:{} [{}] read={} write={} status={}",
                socket.address.as_deref().unwrap_or("?"),
                socket.port.unwrap_or(0),
                socket.socket_type.as_deref().unwrap_or("?"),
                socket.read_bytes,
                socket.write_bytes,
                socket.status.as_deref().unwrap_or("?")
            );
        }
    }
}

pub fn print_performance_report(report: &PerformanceToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Duration:".bright_cyan(), report.duration_secs);
    println!(
        "{} {}",
        "Timeline events:".bright_cyan(),
        report.timeline_event_count
    );
    if let Some(frames) = &report.frames {
        println!(
            "{} {} ({} janky, avg {:.1} ms, worst {:.1} ms)",
            "Frames:".bright_cyan(),
            frames.total_frames,
            frames.jank_frames,
            frames.avg_frame_ms,
            frames.worst_frame_ms
        );
    }
    if !report.top_event_counts.is_empty() {
        println!();
        println!("{}", "Top event counts".bright_white().bold());
        for event in &report.top_event_counts {
            println!("  - {}: {}", event.name, event.count);
        }
    }
    if !report.top_duration_events.is_empty() {
        println!();
        println!("{}", "Slowest events".bright_white().bold());
        for event in &report.top_duration_events {
            println!("  - {}: {:.2} ms", event.name, event.duration_ms);
        }
    }
}

pub fn print_profiler_report(report: &ProfilerToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Duration:".bright_cyan(), report.duration_secs);
    println!("{} {}", "Sample count:".bright_cyan(), report.sample_count);
    if let Some(sample_period_micros) = report.sample_period_micros {
        println!(
            "{} {} µs",
            "Sample period:".bright_cyan(),
            sample_period_micros
        );
    }
    if let Some(max_stack_depth) = report.max_stack_depth {
        println!("{} {}", "Max stack depth:".bright_cyan(), max_stack_depth);
    }
    if !report.hot_functions.is_empty() {
        println!();
        println!("{}", "Hot functions".bright_white().bold());
        for function in &report.hot_functions {
            println!("  - {}: {}", function.name, function.samples);
        }
    }
}

pub fn print_debugger_report(report: &DebuggerToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    if let Some(name) = &report.isolate_name {
        println!("{} {}", "Isolate name:".bright_cyan(), name);
    }
    println!(
        "{} {}",
        "System isolate:".bright_cyan(),
        report.is_system_isolate
    );
    if let Some(kind) = &report.pause_event_kind {
        println!("{} {}", "Pause event:".bright_cyan(), kind);
    }
    if let Some(mode) = &report.exception_pause_mode {
        println!("{} {}", "Exception pause mode:".bright_cyan(), mode);
    }
    println!("{} {}", "Stack frames:".bright_cyan(), report.frame_count);
    if !report.frames.is_empty() {
        println!();
        println!("{}", "Top stack frames".bright_white().bold());
        for frame in &report.frames {
            println!(
                "  - {} ({})",
                frame.function.as_deref().unwrap_or("<unknown>"),
                frame.script_uri.as_deref().unwrap_or("?")
            );
        }
    }
}

pub fn print_rebuilds_report(report: &RebuildsToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    if !report.stats_enabled {
        println!(
            "{}",
            "  Note: rebuild profiling is off — start the app with `--profile-widget-builds` or call `WidgetsBinding.instance.deferFirstFrame` in profile mode for accurate counts."
                .yellow()
        );
    }
    println!(
        "{} {}",
        "Tracked widgets:".bright_cyan(),
        report.total_widgets
    );
    println!(
        "{} {}",
        "Total rebuilds:".bright_cyan(),
        report.total_rebuilds
    );
    if !report.top_widgets.is_empty() {
        println!();
        println!("{}", "Hot rebuilders".bright_white().bold());
        for entry in &report.top_widgets {
            match &entry.location {
                Some(loc) => println!("  - {} × {}  ({})", entry.widget, entry.count, loc),
                None => println!("  - {} × {}", entry.widget, entry.count),
            }
        }
    }
}

pub fn print_inspector_report(report: &InspectorToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!(
        "{} {}",
        "Widget tree nodes:".bright_cyan(),
        report.total_nodes
    );
    println!("{} {}", "Max depth:".bright_cyan(), report.max_depth);
    if let Some(root) = &report.root {
        println!(
            "{} {} ({} children)",
            "Root:".bright_cyan(),
            root.widget,
            root.child_count
        );
        if let Some(loc) = &root.creation_location {
            println!("  at {}", loc.dimmed());
        }
    }
    if let Some(selected) = &report.selected {
        println!();
        println!("{}", "Selected widget".bright_white().bold());
        println!("  - {}", selected.widget);
        if let Some(desc) = &selected.description {
            println!("    {}", desc.dimmed());
        }
        if let Some(loc) = &selected.creation_location {
            println!("    at {}", loc.dimmed());
        }
    }
    if !report.top_widgets.is_empty() {
        println!();
        println!("{}", "Most common widgets".bright_white().bold());
        for entry in &report.top_widgets {
            println!("  - {} × {}", entry.widget, entry.count);
        }
    }
    if !report.top_rebuilders.is_empty() {
        println!();
        println!("{}", "Top rebuilders".bright_white().bold());
        for entry in &report.top_rebuilders {
            println!("  - {} × {}", entry.widget, entry.count);
        }
    }
}

pub fn print_reload_report(report: &ReloadToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}", "Mode:".bright_cyan(), report.mode);
    if report.success {
        println!(
            "{} {} in {} ms",
            "Result:".bright_cyan(),
            "success".green().bold(),
            report.elapsed_ms
        );
    } else {
        println!(
            "{} {} in {} ms",
            "Result:".bright_cyan(),
            "failed".red().bold(),
            report.elapsed_ms
        );
    }
    if let Some(reason) = &report.reason {
        println!("{} {}", "Reason:".bright_cyan(), reason);
    }
    if let Some(libs) = report.reloaded_libraries {
        println!("{} {}", "Libraries reloaded:".bright_cyan(), libs);
    }
    println!(
        "{} {}",
        "Widgets reassembled:".bright_cyan(),
        report.reassembled
    );
    if report.mode == "restart" {
        println!(
            "{}",
            "  Note: full hot restart (state reset) requires `flutter run` to be the controlling process. \
This forces a reload of all sources and reassembles the widget tree, but constructor state is preserved.".dimmed()
        );
    }
}

pub fn print_logging_report(report: &LoggingToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Duration:".bright_cyan(), report.duration_secs);
    println!("{} {}", "Total events:".bright_cyan(), report.total_events);
    if !report.stream_counts.is_empty() {
        println!();
        println!("{}", "Stream counts".bright_white().bold());
        for count in &report.stream_counts {
            println!("  - {}: {}", count.name, count.count);
        }
    }
    if !report.entries.is_empty() {
        println!();
        println!("{}", "Recent log entries".bright_white().bold());
        for entry in &report.entries {
            println!(
                "  - [{}] {}",
                entry.stream,
                entry.message.as_deref().unwrap_or("<no message>")
            );
        }
    }
}
