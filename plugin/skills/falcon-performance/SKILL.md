---
name: falcon-performance
description: "Use for Flutter app performance questions instead of guessing from the code: jank, lag, slow or stuttering UI, widgets rebuilding too often, memory leaks or growth, CPU use, which network calls the app makes, benchmarking before and after a change. Measures the running app with Falcon: memory after GC, rebuild counts, frame timings, network."
---

# Measure Flutter performance with Falcon

All measurements come from `app_metrics {kind, ...}` on an app started with `run_app` (or `attach` with a VM service URI). Simulators and emulators only run debug builds, which are slower and use more memory than release: compare debug with debug, and say so in the report.

## Memory: leak or garbage?

- `app_metrics {kind: "memory"}`: Dart heap used/capacity, external memory, top allocations.
- A heap that grows proves nothing until a full collection: `app_metrics {kind: "memory", gc: true}` runs one first (`after_gc: true`). A heap that stays up after GC holds live objects.
- Protocol: `gc: true` baseline, run the flow N times, `gc: true` again. Report growth per repetition. A flat line after the first round (JIT warm-up) is healthy; steady growth per round is a leak candidate.
- Find the cause in `top_allocations`: `Instructions` growing means compiled code (debug JIT or code evaluated in the app), not app data. Growing app classes (controllers, models, lists of your types) point at the leak.
- Cross-check with the OS: Android `adb shell dumpsys meminfo <package>` (PSS); iOS simulator, the app's footprint on the host.

## Rebuilds and jank

- `app_metrics {kind: "rebuilds", steps: [...]}` counts rebuilds during the flow. Without `steps` (or acting during `duration_secs`) the count is empty.
- Every button rebuilding on one keypress means state lives too high: move it into a `ValueNotifier` / `ValueListenableBuilder`, a smaller `StatefulWidget`, or a selector.
- `app_metrics {kind: "performance", steps: [...]}`: frame timings (`frames`: total, jank, worst) and the longest timeline events. `kind: "trace"` ties janky frames to rebuilds (`jank_ms` threshold).
- `kind: "profiler"` samples CPU; `kind: "network"` lists HTTP requests and sockets in the window; `kind: "routes"` logs navigation.

## Benchmarks

- Same device, same build mode, cold start for each run, at least 3 runs; report medians and each run's baseline.
- Drive the flow identically every run (`interact` `steps`, or `adb shell input tap` for an outside-the-VM control).
- Run platforms one after another, never two `flutter run`s of the same app at once.
- Any surprising result gets a control: change one thing (the tap method, `gc`, the device) and see if it moves. Falcon's own `interact` adds nothing per step since its in-app helper is installed once; an older Falcon evaluated code per tap and grew the heap by about 0.3 MB per tap.

## Report

Device and build mode, the protocol (runs, rounds, steps), medians with per-round growth, the GC'd numbers, the suspect allocations or widgets, and what would confirm the fix (the same benchmark after the change).
