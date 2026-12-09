//! Tool definitions (names, descriptions, input schemas) for the runtime
//! tools dispatched by `runtime_inspect`.

use serde_json::{json, Value};

use super::runtime_tools::runtime_schema;
use super::schema::JSON_SCHEMA_DRAFT_07;
use super::tools::ToolDefinition;

pub const METRIC_KINDS: &[&str] = &[
    "memory",
    "network",
    "performance",
    "profiler",
    "rebuilds",
    "trace",
    "routes",
];

fn def(name: &str, description: &str, input_schema: Value) -> ToolDefinition {
    ToolDefinition {
        name: name.to_string(),
        description: description.to_string(),
        input_schema,
    }
}

/// Definitions of every runtime tool `runtime_inspect` dispatches.
pub fn definitions() -> Vec<ToolDefinition> {
    let mut defs = lifecycle_definitions();
    defs.extend(observe_definitions());
    defs
}

/// `run_app`, `stop_app` and `reload`.
fn lifecycle_definitions() -> Vec<ToolDefinition> {
    vec![
        def(
            "run_app",
            "Start the Flutter app with `flutter run` and keep it running for the other runtime tools. Returns once the app is up (or fails with the build output), with a `devtools` block: the DevTools link, whether the app shows Falcon's DevTools tab (`falcon_tab`), a link straight to it (`falcon_tab_url`) and a `hint`. Calling it again for the same project returns the running app. Use this instead of `flutter run` in a shell, and don't start a second app. `permissions` pre-grants camera, photos, location, microphone, notifications or contacts on an Android device or iOS simulator so system prompts don't block the run; the result reports each grant, and a failed grant never fails run_app.",
            json!({
                "$schema": JSON_SCHEMA_DRAFT_07,
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "path": { "type": "string", "default": ".", "description": "Flutter project directory" },
                    "device": { "type": "string", "description": "Device id from `flutter devices`: an Android emulator or device id (emulator-5554), an iOS simulator UDID (5CAA6989-ACDC-4820-9353-F91B07BA0174) or iPhone id, macos, chrome, or flutter-tester for a headless run" },
                    "target": { "type": "string", "description": "Entry point, e.g. lib/main_dev.dart" },
                    "flavor": { "type": "string", "description": "Build flavor, passed as --flavor" },
                    "extra_args": { "type": "array", "items": { "type": "string" }, "description": "More `flutter run` arguments, e.g. [\"--dart-define=ENV=dev\"]" },
                    "timeout_secs": { "type": "integer", "default": 300, "description": "How long to wait for the build and launch" },
                    "permissions": {
                        "type": "array",
                        "items": { "type": "string", "enum": crate::runtime::native::permissions::PERMISSIONS },
                        "uniqueItems": true,
                        "description": "Permissions to grant before launch: adb `pm grant` on Android (after install), `simctl privacy grant` on the iOS simulator. Set `device` so iOS grants can happen before launch."
                    }
                }
            }),
        ),
        def(
            "stop_app",
            "Stop the app started by run_app, instead of killing `flutter run` yourself. With apps running for several projects, pass `path` to choose one.",
            json!({ "$schema": JSON_SCHEMA_DRAFT_07, "type": "object", "additionalProperties": false, "properties": { "path": { "type": "string", "description": "Flutter project whose app to stop (needed only when several run)" } } }),
        ),
        def(
            "reload",
            "Hot reload the running app after editing Dart code (or hot restart with full_restart). Through run_app this recompiles your changes and reports compile errors. Use this instead of pressing r or R in a terminal.",
            runtime_schema(json!({ "full_restart": { "type": "boolean", "default": false, "description": "Hot restart instead of hot reload (resets app state)" } }), &[]),
        ),
    ]
}

/// The tools that read or measure the running app.
fn observe_definitions() -> Vec<ToolDefinition> {
    vec![
        def(
            "widget_tree",
            "Read the running app's screen as text. mode=visible (default) lists on-screen text, buttons, fields and controls with their positions, ready to use with interact. mode=inspector returns the Flutter inspector's widget tree summary. native=true adds a `native` section on Android listing what the OS draws (permission dialogs, sheets) from uiautomator; it cannot be tapped with interact. Far cheaper than a screenshot, so use it first to check what the app shows.",
            runtime_schema(
                json!({
                    "mode": { "type": "string", "enum": ["visible", "inspector"], "default": "visible", "description": "visible: on-screen elements with positions; inspector: widget tree summary" },
                    "limit": { "type": "integer", "default": 150, "description": "Most elements to list in visible mode" },
                    "native": { "type": "boolean", "default": false, "description": "Android only: also list native UI (system dialogs, sheets) from `uiautomator dump`, with bounds in device pixels" },
                    "device": { "type": "string", "description": "Device id for native=true. Defaults to the run_app device." }
                }),
                &[],
            ),
        ),
        def(
            "logs",
            "Read what the app printed, including Flutter framework errors and exceptions. With run_app, returns buffered output since `since` (pass back next_cursor to get only new lines). Otherwise listens on the VM Service for listen_secs. Use this instead of tailing `flutter run` output.",
            runtime_schema(
                json!({
                    "since": { "type": "integer", "default": 0, "description": "Cursor from a previous call's next_cursor" },
                    "errors_only": { "type": "boolean", "default": false, "description": "Only errors, with each Flutter error block kept whole" },
                    "limit": { "type": "integer", "default": 200, "description": "Most lines to return (the newest)" },
                    "listen_secs": { "type": "integer", "default": 3, "description": "Listening window when not using run_app" }
                }),
                &[],
            ),
        ),
        def(
            "tree_diff",
            "Compare the widget tree before and after a short window (duration_secs, during which you or the app can act, or `steps` to perform) and report which widgets appeared or disappeared. Text widgets include their rendered text, so a label or display change shows up as one removed and one added entry.",
            runtime_schema(json!({
                "duration_secs": { "type": "integer", "default": 5, "description": "Seconds between the two snapshots (max 120); not used with `steps`" },
                "steps": super::interact_tool::steps_schema("between the two snapshots (the second is taken once they settle)")
            }), &[]),
        ),
        def(
            "app_metrics",
            "Measure the running app: memory, network, performance (frame timeline), profiler (CPU), rebuilds (widgets rebuilding most), trace (janky frames tied to rebuilds) or routes (navigation events).",
            runtime_schema(
                json!({
                    "kind": { "type": "string", "enum": METRIC_KINDS, "description": "What to measure" },
                    "gc": { "type": "boolean", "default": false, "description": "memory: run a full garbage collection first, so the heap counts only live objects. Use it to tell a leak (heap stays up after GC) from garbage not yet collected" },
                    "duration_secs": { "type": "integer", "default": 5, "description": "Seconds to record (default 5, max 120). Used by every kind except memory; for rebuilds, act in the app during this window, since only rebuilds inside it are counted." },
                    "steps": super::interact_tool::steps_schema("during the window, starting 0.5 s in (not with kind memory). Rebuilds only count inside the window, so this is how to measure a flow"),
                    "jank_ms": { "type": "number", "default": 16, "description": "Frame time that counts as jank (trace)" }
                }),
                &["kind"],
            ),
        ),
        def(
            "journey",
            "Record the running app for duration_secs, taking a screenshot every interval_secs, and report each distinct screen with heap and dropped-frame figures. Returns the first screenshots of new screens as images.",
            runtime_schema(
                json!({
                    "device": { "type": "string", "description": "Device id for the `flutter screenshot` fallback" },
                    "duration_secs": { "type": "integer", "default": 15, "description": "Max 120" },
                    "steps": super::interact_tool::steps_schema("while recording, starting 0.5 s in, so the journey captures a flow"),
                    "interval_secs": { "type": "integer", "default": 3, "description": "Seconds between screenshots" },
                    "output_dir": { "type": "string", "description": "Defaults to a new folder in the project's .falcon-data/outputs/journeys/" },
                    "max_images": { "type": "integer", "default": 4, "description": "Most new-screen screenshots to return inline (max 10)" }
                }),
                &[],
            ),
        ),
        def(
            "verify",
            "Run one of the app's integration tests (integration_test/...) on an exact device and keep the evidence: pass/fail per test, device details and logs.",
            json!({
                "$schema": JSON_SCHEMA_DRAFT_07,
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "path": { "type": "string", "default": ".", "description": "Flutter project directory" },
                    "target": { "type": "string", "description": "Test file inside integration_test/, e.g. integration_test/login_test.dart" },
                    "device": { "type": "string", "description": "Exact device id; never falls back to another device" },
                    "timeout_secs": { "type": "integer", "default": 180, "description": "Deadline in seconds, device discovery included" },
                    "output_dir": { "type": "string", "description": "New directory for evidence; defaults to a new folder in the project's .falcon-data/outputs/verify/" },
                    "physical_camera": { "type": "boolean", "default": false, "description": "Require a physical iOS/Android device (for camera tests)" }
                },
                "required": ["target", "device"]
            }),
        ),
    ]
}
