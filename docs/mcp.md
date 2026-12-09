# Falcon MCP server

`falcon-mcp` is the Model Context Protocol server for Falcon. It speaks
JSON-RPC over stdio so any MCP-aware agent (Claude Code, Cursor, etc.) can
call Falcon as a tool.

The surface is **locked at 26 tools**: nine that analyze code, sixteen that
run, watch and drive the app, and `generate_report`, which writes the session
recording as one page. Older names (`falcon_*`) are still accepted for
one release as aliases. They go to the same handler but do **not** appear in
`tools/list`, and each call logs a `log::warn!` line.

## The 26 canonical tools

### Code

| Name             | What it does                                                                                 | Required args  |
|------------------|----------------------------------------------------------------------------------------------|----------------|
| `lint_file`      | Analyze a single Dart file. Fast, for "after you generated or edited a file" loops.          | `file_path`    |
| `lint_diff`      | Analyze only Dart files changed vs. `base_ref` (default `origin/main`).                      | `path`         |
| `review`         | Full-project analysis: issues with rule, severity, file, line, message.                      | `path`         |
| `explain`        | Explain a rule: rationale, good and bad examples, exceptions.                                 | `rule`         |
| `fix_safe`       | Auto-fix suggestions. Preview by default; `preview:false` writes changes.                    | `path`         |
| `doctor`         | Diagnose the Flutter toolchain; with `execute:true` and `decisions`, install what's missing. | `path`         |
| `score`          | 0-100 AI Code Quality Score across six dimensions, with findings.                            | `path`         |
| `conventions`    | The project's own conventions (state management, naming, structure) to match.                | `path`         |
| `generate_tests` | Golden tests per widget (`kind:golden`) or unit test stubs (`kind:unit`). Preview by default. | `path`, `kind` |

### Running app

| Name          | What it does                                                                                       | Required args      |
|---------------|----------------------------------------------------------------------------------------------------|--------------------|
| `preflight`   | In a few seconds, no screenshot: SDK, devices, pub get, run_app session, VM Service, route, recent errors, `next_steps`. | none |
| `run_app`     | Start the app with `flutter run` and keep it running for the tools below.                          | none               |
| `stop_app`    | Stop that app.                                                                                     | none               |
| `reload`      | Hot reload (or `full_restart`) after an edit; reports compile errors.                              | none               |
| `screenshot`  | PNG of the screen, returned as an image.                                                           | none               |
| `widget_tree` | The screen as text: on-screen text, buttons, fields and controls with positions (or the inspector tree). | none         |
| `interact`    | Tap, long press, type, scroll, go back, or wait for a widget.                                      | `action`           |
| `run_flow`    | Run a whole multi-step flow (taps, typing, waits, assertions, screenshots) in one call; one report. | `steps` or `file`  |
| `mock_api`    | Fake backend responses in the app with no code change: `start`, `add_rule`, `list`, `observed`, `stop`. | `action`      |
| `deep_link`   | Open a link warm (app running) or `cold` (the link launches the app, then Falcon re-attaches); route before/after, `matched`, screen, errors. | `uri` |
| `simulate_process_death` | Android: background the app, kill it, restore it from recents, re-attach; what route and typed text were lost. | none |
| `logs`        | What the app printed, including whole Flutter error blocks. Cursor-based.                          | none               |
| `tree_diff`   | Widgets that appeared or disappeared over a short window.                                          | none               |
| `app_metrics` | `memory`, `network`, `performance`, `profiler`, `rebuilds`, `trace` or `routes`.                   | `kind`             |
| `journey`     | Screenshot every few seconds and report each distinct screen; returns new-screen images.           | none               |
| `verify`      | Run one `integration_test` file on an exact device and keep the evidence.                          | `target`, `device` |

### Session report

| Name              | What it does                                                                                     | Required args |
|-------------------|--------------------------------------------------------------------------------------------------|---------------|
| `generate_report` | Write the session recording as one self-contained page (every call with arguments, results, timings and screenshots) to attach to a pull request. | none (`path`, `out`) |

All schemas are JSON-Schema draft-07 and surfaced via the standard MCP
`inputSchema` field on `tools/list`. The canonical argument structs and schema
builders live in `src/mcp/schema.rs`; `src/mcp/tools.rs` only advertises and
dispatches them.

### `lint_file`

`lint_file` accepts `file_path` and an optional `source` string for generated or
edited code that has not been written to disk yet. Pass `project_root` when the
caller wants resolver-backed cross-file rules, such as lifecycle checks that
need inheritance facts from the rest of the project. Without `project_root`,
`lint_file` keeps the original fast single-file behavior.

Disk-backed calls are cached under `${TMPDIR}/falcon-mcp/` and version-scoped by
the Falcon crate version. Cache entries validate the file mtime and SHA-256 of
the current source before reuse, so rewritten files with the same path are
recomputed.

Request:

```json
{
  "file_path": "lib/main.dart",
  "source": "class badName { void run() { print('debug'); } }",
  "project_root": "."
}
```

Response:

```json
{
  "file": "lib/main.dart",
  "issue_count": 1,
  "issues": [
    {
      "rule": "avoid-print",
      "message": "Avoid print statements in production code",
      "severity": "Warning",
      "line": 1,
      "column": 30
    }
  ]
}
```

### `lint_diff`

`lint_diff` shells out to `git diff --name-only --diff-filter=ACMR
<base_ref>...HEAD`, keeps existing `.dart` files, and analyzes only that
scoped file list.

Request:

```json
{
  "path": ".",
  "base_ref": "origin/main"
}
```

Response:

```json
{
  "path": ".",
  "base_ref": "origin/main",
  "changed_file_count": 1,
  "file_count": 1,
  "issue_count": 0,
  "changed_files": ["lib/main.dart"],
  "issues": []
}
```

If no Dart files changed, the tool returns zero counts and an empty issue
list. If the base ref is missing, the git error is returned to the caller.


With `triage: true`, `lint_diff` also returns `review`: a `verdict` (`request_changes`, `approve_with_suggestions` or `approve`), `must_fix` (findings from rules whose own default is Error: security, lifecycle, lost errors), `should_fix` (Warning rules), `style` (Info rules, counted per rule), `manual_checks` chosen from what the changed code contains, and `markdown` ready to post on a pull request. Duplicate findings collapse. The same review is `falcon review <path> --diff <ref> --format review`.

### `review`

`review` runs full-project Falcon analysis. `preset` is optional and may be one
of `recommended`, `strict`, `flutter`, `riverpod`, `bloc`, `performance`, or
`ai-generated`.

Request:

```json
{
  "path": ".",
  "preset": "ai-generated"
}
```

Response:

```json
{
  "file_count": 12,
  "issue_count": 1,
  "issues": [
    {
      "rule": "avoid-print",
      "message": "Avoid print statements in production code",
      "severity": "Warning",
      "file": "lib/main.dart",
      "line": 8,
      "column": 5
    }
  ]
}
```

### `explain`

`explain` returns Falcon's built-in rule explanation, including examples and
exceptions.

Request:

```json
{
  "rule": "avoid-empty-catch"
}
```

Response:

```json
{
  "rule": "avoid-empty-catch",
  "category": "error-handling",
  "severity": "warning",
  "summary": "Empty catch blocks hide failures.",
  "why": "Silent failures make generated code harder to debug.",
  "bad_example": "try { risky(); } catch (e) {}",
  "good_example": "try { risky(); } catch (e, st) { log(e, st); }",
  "exceptions": "Only suppress intentionally with a comment."
}
```

### `fix_safe`

`fix_safe` generates safe fixes. It previews by default; pass `preview:false`
only when the caller explicitly wants Falcon to apply auto-fixable changes.

Request:

```json
{
  "path": ".",
  "preview": true
}
```

Response:

```json
{
  "preview": true,
  "fix_count": 1,
  "fixes": [
    {
      "rule": "avoid-print",
      "file": "lib/main.dart",
      "line": 8,
      "original": "print('debug');",
      "replacement": "debugPrint('debug');",
      "description": "Use debugPrint for debug logging."
    }
  ]
}
```

## Running-app tools

These tools let an agent check a change in the running app: start the app,
edit, hot reload, read the screen, use the app and read runtime errors.

They are in Falcon 0.7.0 and later. Falcon 0.6.0 has none of them; run
`falcon --version` to see what is installed.

### Where they have been run

| Target | Status |
|---|---|
| macOS desktop, debug build | Run end to end, see [loop-evidence](loop-evidence/README.md) |
| iOS simulator, debug build | Run end to end, see [loop-evidence](loop-evidence/README.md) |
| Android emulator, debug build | `run_app`, `widget_tree`, `interact`, `reload`, `logs`, `app_metrics`, `tree_diff` and `stop_app` run on an API 36 emulator. `screenshot` used to crash the app there (the engine capture under Impeller); it now uses the inspector capture or `adb screencap` on Android |
| Physical Android phone | Not tested |
| Physical iPhone or iPad | Not tested |
| Windows and Linux desktop | Not tested |
| Flutter web | `screenshot` is not supported; the other tools are not tested |
| Profile and release builds | `widget_tree` and `interact` do not work |

Known limits:

- Falcon does not edit your code to fix a runtime error. The agent reads
  `logs` and makes the edit itself.
- `verify` reports `status: failed` without the reason; the test's own error
  text is "See exception logs above". Read the files in `output_dir`.
- A failed `verify` is not an MCP error (`isError` stays false). Check
  `status`.
- On a screen whose content overflows by more than about 4096 physical
  pixels, the `inspector` screenshot has fewer pixels than the screen.
- `interact` with `type` needs `find`; only `tap` and `long_press` take a
  `widget_tree` index alone.

### Which app they target

Each project runs its own app: `run_app` for a second project starts alongside the first, and tools pick one with `path` (required once more than one runs). A running app is recorded in `<project>/.falcon-data/runtime/app.json`, so other Falcon processes can attach to it. See [project data](project-data.md).

`run_app` starts `flutter run --machine` and keeps it alive across calls, one
app per project. The other running-app tools use the running app by default,
or the one for `path` when several run. Another Falcon server can attach to it
through `app.json` to inspect and drive it (`reload` and `logs` then go through
the VM Service, and `logs` listens for a window instead of returning the
buffered history), but only the server that started an app can `stop_app` it:
stop it from there, or it stops when that server exits. To use
an app you started yourself, pass `attach` with the VM Service URI that
`flutter run` prints; `path` names the project when it can't be inferred.

```json
{ "path": ".", "device": "emulator-5554" }
```

`run_app` returns once the app is up, or fails with the end of the build
output. Calling it again for the same project returns the running app; another
project starts alongside it. Set `device` to `flutter-tester`
for a headless run that needs no simulator or emulator. When the MCP server
exits, it stops the app.

Through `run_app`, `reload` is a real hot reload: the flutter tool recompiles
the changed sources first, so the result carries `success`, the tool's
message and `errors_since_reload` (compiler errors included). With `attach`
it falls back to the VM Service, which can't recompile, and says so in `note`.

`run_app` also switches off Flutter's structured errors, which `flutter run
--machine` turns on for IDEs and which would otherwise keep framework
exceptions out of the app's output. `logs` returns that output since `since`;
pass back `next_cursor` to read only new lines. With `errors_only`, each
`══╡ EXCEPTION CAUGHT … ╞══` block comes back whole, stack included.

### Reading and using the screen

`widget_tree` (default `mode: visible`) lists what is on screen: text, buttons,
fields, toggles, list tiles and icons, each with a label, its `ValueKey` if any,
and `rect` as `[left, top, width, height]` in logical pixels. Widgets covered by
another route or a dialog are left out and counted in `covered_count`.

`interact` acts on a widget chosen by `find`, whose fields must all match:
`text`, `text_contains`, `key` (a `ValueKey` value), `type`, `tooltip` or
`label` (Semantics). Actions:

| `action`     | Needs                                    | Does                                                         |
|--------------|------------------------------------------|--------------------------------------------------------------|
| `tap`        | `find`, or `x` and `y`                   | Pointer down and up at the widget's centre.                  |
| `long_press` | `find`                                   | Holds for 700 ms.                                            |
| `type`       | `find`, `text` (optional `submit`)       | Focuses the nearest text field and replaces its text; fires `onChanged`. |
| `scroll`     | `find`, or `dx`/`dy` (optional `within`) | Brings the widget into view, paging through lazy lists to build it; or scrolls the first list that can scroll. |
| `back`       | nothing                                  | Pops the current route, like the system back button.         |
| `wait`       | `find` (optional `gone`, `timeout_ms`)   | Waits for the widget to appear, or disappear.                |
| `steps`      | `steps`: a list of the actions above     | Runs them in order in one call, waiting for each one's frame, and settles once at the end. |

A `find` that matches more than one widget is refused with the candidates
listed; pass `index` to pick one. `tap` and `long_press` also take `index`
without `find`: that is the element `widget_tree` lists at that index. Nothing is tapped on a guess, and a `find`
whose matches are all covered by another screen or dialog is refused. An
explicit `index` or an `x`/`y` tap is not checked for cover. After each action the result says
what it hit, which labels `appeared` and `disappeared` once the screen settled,
and `changed`: keyed widgets whose text changed, such as a display going from
`0` to `15`. Pass `screen: "full"` to also get every element on screen
(`screen_after`), or `screen: "none"` for only the target. The target gives
`match_index` (its place among `find`'s matches, which `index` picks),
`screen_index` (its number in `widget_tree`) and its key. The screen counts as settled once the frame the
action caused is drawn and two reads 100 ms apart agree, so page transitions
finish first but an ink ripple doesn't hold it up. Something that arrives later,
such as a network reply, may not be there yet: follow with `wait` for it.

```json
{
  "target": { "widget": { "type": "FilledButton", "label": "=", "key": "btn_equals", "match_index": 0, "screen_index": 18, "rect": [276, 700, 90, 72] }, "position": [321, 736] },
  "appeared": ["Text: 15"],
  "disappeared": ["Text: 3"],
  "changed": [{ "key": "display", "before": "3", "after": "15" }]
}
```

A whole flow can go in one call:

```json
{ "action": "steps", "steps": [
  { "action": "tap", "find": { "key": "btn_1" } },
  { "action": "tap", "find": { "key": "btn_plus" } },
  { "action": "tap", "find": { "key": "btn_2" } },
  { "action": "tap", "find": { "key": "btn_equals" } }
] }
```

`interact` and `widget_tree` need a debug build and nothing added to the app's
code. The first call installs a small Dart helper in the running app (a VM
Service extension, `ext.flutter.falconInteractV4`); every step after that calls
it, so steps compile nothing and don't add to the app's memory.

### Running a whole flow

`run_flow` runs many steps in one call and returns one compact report:
`passed`, a `summary` (total, passed, failed, skipped) and one row per step
with its `status` and `duration_ms`. Pass the steps inline (`steps`) or a
YAML/JSON flow file (`file`, the format `falcon flow run` reads):

```yaml
name: login
vars:
  EMAIL: demo@example.com
  PASSWORD: { env: DEMO_PASSWORD, secret: true }
steps:
  - tap: { find: { text: Sign in } }
  - type: { find: { key: email }, text: "${EMAIL}" }
  - type: { find: { key: password }, text: "${PASSWORD}", submit: true }
  - wait_for: { find: { text: Welcome }, timeout_ms: 8000 }
  - assert_text: { find: { key: greeting }, contains: "${EMAIL}" }
  - assert_not_visible: { find: { text: Error } }
  - screenshot: home
  - back
```

Steps are `tap`, `long_press`, `type`, `scroll`, `back`, `wait_for`,
`assert_visible`, `assert_not_visible`, `assert_text` (`equals` or
`contains`), `screenshot`, `reload` (`full_restart` for a hot restart) and
`deeplink` (`uri`, `cold`, `expect_route`, `timeout_ms`; see [Deep links and
process death](#deep-links-and-process-death); MCP only, since `falcon flow
run` has no app session to restart); any step can carry a `name` for the
report. Selectors are the `find` object
`interact` takes, plus `index`, and are refused the same way when ambiguous
or covered. `${NAME}` is replaced from `vars` (`$${` is a literal `${`); a
variable marked `secret` is shown as `***` everywhere in the report. The run
stops at the first failed step and reports the rest as skipped, unless
`continue_on_failure`. A failed step carries its `error`, `near_matches` (what
is on screen that looks like a selector that missed) and a `screenshot`,
which is also returned as an image. `junit` writes a JUnit XML report too.

Each call runs on one app: the one `run_app` started (only one is kept
running) or the one whose VM Service URI is passed as `attach`. To cover
several devices, call `run_flow` once per device with its `attach` URI.

### `mock_api`

Fake backend responses in the running app with no code change, e.g. make
`GET /orders` return an empty list, 500 items or a 500 error, then look at the
screen.

```json
{ "action": "start", "rules": [ { "id": "empty", "method": "GET", "path": "/orders", "body": [] } ] }
{ "action": "add_rule", "rule": { "id": "down", "method": "GET", "path": "/orders", "status": 500, "body": { "error": "down" }, "delay_ms": 800 } }
{ "action": "observed", "since": 0 }
{ "action": "stop" }
```

A rule matches `method` (default any), a `path` pattern (`/orders`, `/orders/*`
or `/orders/:id` for one segment, `/api/**` for any rest), and optionally
`host` (`api.example.com`, `*.example.com`) and `query` (`"*"` = any value).
It answers with `status`, `headers` and one of `body` (JSON), `body_text` or
`body_file` (relative to the project directory), after `delay_ms`. The last
matching rule wins; `add_rule` with an existing `id` replaces that rule.
Requests no rule matches are passed through to the real host. `observed`
reports method, host, path, outcome and status only, with secret-looking
query values redacted.

How it works: Falcon runs a small HTTP server on 127.0.0.1 and evaluates Dart
in the app isolate (in `dart:_http`) that sets `HttpOverrides.global` and gives
every `HttpClient`, existing ones included, a `connectionFactory` that opens a
plain socket to that server. For `https://` URLs the app then speaks plain
HTTP to the server (no certificate involved), and the server makes the real
TLS connection for pass-through. `stop`, `stop_app` and the MCP server exiting
remove the hook; if Falcon dies first, the app finds the server gone and
connects directly again. The hook stays until the app restarts, though, and
the app cannot tell the mock server from another program that later listens
on the same port: that program would receive the app's requests, `https://`
ones included, unencrypted. After a crash, restart the app (a hot restart is
enough).

| Target | Status |
|---|---|
| macOS desktop, debug build | Run end to end (mock, `add_rule`, pass-through, `stop`, hot restart) |
| Dart VM app on macOS | Run end to end, including a client mid-connect and Falcon killed without `stop` |
| iOS simulator | Not tested; dials 127.0.0.1, which the simulator shares with the host |
| Android emulator or device | Not tested; uses `adb reverse`. If that fails, an `emulator-*` device falls back to 10.0.2.2; any other device is refused, because 10.0.2.2 may be another host on its network |
| Physical iPhone, Flutter web | Not supported |
| Profile and release builds | Not supported (no expression evaluation) |

Only `dart:io` `HttpClient` traffic is hooked: `package:http`'s `IOClient`,
Dio's default adapter, `NetworkImage` and `WebSocket`. `cupertino_http`,
`cronet_http` and native SDKs are not. A hot restart removes the hook (`list`
says so); call `start` again. A backend with a self-signed certificate fails
on pass-through, because the server checks certificates against the system
trust store. For manual use, `falcon mock serve --rules rules.yaml [--attach
<vm-service-uri>]` runs the same server until Ctrl-C.

### Deep links and process death

`deep_link` opens a link in the app and reports where it landed. Without
`cold`, the app from `run_app` keeps running: Falcon reads the route, sends
the link, and waits up to `timeout_ms` (default 10000) for the route to change
(or to become `expect_route`). With `cold: true` it stops the app (`stop_app`,
then `am force-stop` or `simctl terminate`, checked with the process list),
sends the link so it launches the app, and re-attaches a session to the new
process, so `widget_tree`, `interact`, `reload`, `logs` and `screenshot` keep
working.

```json
{ "uri": "myapp://app/details/7", "expect_route": "/details/7" }
{ "uri": "myapp://app/details/7", "cold": true, "expect_route": "/details/7" }
```

The link is sent with `adb -s <serial> shell am start -W -a
android.intent.action.VIEW -d '<uri>' <applicationId>` (the applicationId comes
from `android/app/build.gradle(.kts)`) or `xcrun simctl openurl <udid> <uri>` on
a booted iOS simulator. Physical iPhones, desktop and web are refused with the
reason. The result has `route_before`, `route_after`, `matched` (with
`expect_route`; a trailing slash, and a query or fragment you did not ask for,
are ignored), `screen` (the visible elements as `widget_tree` lists them,
compact), `fields` (text fields and their contents), `errors` logged since the
link, `sent` (the command, and on Android `am`'s launch state and time),
`waited_ms` and `elapsed_ms`. A warm link also reports `navigation_event`, the
route of the first `Flutter.Navigation` event the app posted.

The route is read in the app by Falcon's helper: the current route of every
navigator on screen (`MaterialApp.routes`, `go_router` and `auto_route` all
build `ModalRoute`s). `Flutter.Navigation` events only exist from the moment
Falcon subscribes, so after a cold start the helper is the only source. When
no route can be read, `route_after` and `matched` are null, a note says so,
and the result carries `screen_before` so the screens can be compared.

In `run_flow`, `{"deeplink": {"uri": "...", "cold": true, "expect_route": "/details"}}`
does the same; landing on another route (or on one that can't be read) fails
the step, and the flow follows the app to its new session so later steps still
reach it.

Re-attaching uses `flutter attach --machine`, which speaks the same daemon
protocol as `flutter run --machine` (`app.start` with `launchMode: attach`,
`app.debugPort`, `app.started`, `app.restart`, `app.detach`, `app.stop`). On
Android, `--app-id <applicationId>` discovery finds an app that is already
running (it reads past logcat lines). On the iOS simulator, discovery only
finds apps launched after `flutter attach` starts, so Falcon reads the URL the
process logged (`The Dart VM service is listening on ...`, via `simctl spawn
<udid> log show`) and passes it as `--debug-url`; that is also the Android
fallback, from logcat, when discovery finds nothing. The session reports `via:
"flutter attach"` and how it attached in `attach_method`.

`simulate_process_death` (Android) records the route, screen and text fields,
lets go of the app with `app.detach` (stopping the session would force-stop
the app and discard its saved state), presses Home, waits `background_ms`
(default 1500), kills the process with `am kill <package>` and checks with
`pidof` that it is gone (if `am kill` declines because Android does not
consider the app safe to kill, it uses `run-as <package> kill -9 <pid>`, which
debug builds allow). It then brings the task back the way the launcher does
(`am start -W -a MAIN -c LAUNCHER -f 0x10200000 -n <launcher activity>`);
Android answers "its current task has been brought to the front" (reported as
`resumed.task_reused`) and recreates the activity from its saved state. Falcon
re-attaches and records the same things again. The result has `before`,
`after`, `restored_route`, `lost` (the route, typed field values and on-screen
elements present before and missing after), `errors` and `notes`. On the iOS
simulator it is refused: `simctl terminate` is a user-initiated quit, after
which iOS discards the state-restoration data, so a result would not match a
real device.

| Target | `deep_link` | `simulate_process_death` |
|---|---|---|
| Android emulator (API 36), debug build | Run end to end: warm and cold, `run_flow` step | Run end to end: restored and not-restored screens |
| iOS simulator, debug build | Run end to end: warm and cold, `run_flow` step | Refused with the reason |
| Physical Android phone | Not tested | Not tested |
| Physical iPhone, desktop, web | Refused | Refused |

The first time a custom-scheme link is opened from `simctl`, iOS asks "Open
in <app>?" and waits for a tap; a cold link then fails with that hint.
Accept it once on the simulator. On the iOS simulator, errors printed before
Falcon attached after a cold start are not captured; on Android they are read
from logcat.

### `screenshot`, `journey`, metrics and tests

`screenshot` tries the Flutter rasterizer first, then the Flutter inspector
(the path used under Impeller), then `flutter screenshot`; Flutter web isn't
supported. The inspector image is cut to the screen, so content that overflows
is not drawn below it. The PNG comes back as an
`image` content block (unless `include_image:false`) and is written to `out` or
a new file in the project's `.falcon-data/outputs/screenshots/` (see [project data](project-data.md#outputs)). `journey` returns up to `max_images` screenshots of new
screens the same way.

`app_metrics`, `tree_diff`, `journey` and VM-based `logs` record for a window
of at most 120 seconds. `tree_diff`, `app_metrics` and `journey` take `steps`
(the same list as `interact`'s) to perform a flow during the window, for
clients that make one call at a time; what they did comes back as `acted`. `app_metrics kind=memory` takes
`gc: true` to run a full garbage collection first, so a heap that stays up is
live objects, not garbage waiting to be collected. `verify` runs `flutter test` on one `integration_test`
file on the exact `device` given and writes its evidence to a new directory.

Every call has a deadline. Over the HTTP bridge (`falcon x api`) the
running-app tools are not listed, and calls to them are refused.
`generate_tests` previews there but can't write.

## Session recording and report

`falcon-mcp` records every tool call to `<project>/.falcon-data/sessions/<id>/`:

| File | Contents |
|---|---|
| `session.json` | Start and end time, MCP client name and version, Falcon version, project, the app's theme colour, the live server URL |
| `events.jsonl` | One line per call: tool, arguments, ok/failed, start time, duration, result (results over 256 KB are stored truncated) |
| `images/` | PNGs the tools returned (`screenshot`, `journey`), named by call number |

The project is the nearest folder with a `pubspec.yaml` above the first `path` argument, or the server's working directory when it is a Flutter project. Calls made before the project is known are kept in memory and written once it is.

Secrets stay out of the recording: text typed (with `interact` or a `run_flow`
`type` step) into a field whose finder looks like a password, PIN, OTP or token,
values under secret-looking keys, `--dart-define=API_TOKEN=…` values and
token-like strings are replaced by `[redacted]` before an event is written, and
a withheld value is scrubbed from that call's result too.

An agent can write the page itself with the `generate_report` tool (`out` for a
single file with screenshots embedded); it returns the path, the live URL and a
short summary: calls, failures, tools used, screenshots and duration.

Render a session as a DevTools-style page:

```bash
falcon x session list .               # sessions in this project, newest first
falcon x session report .             # newest session -> <session>/report.html
falcon x session report <session-dir> --out run.html   # single file with screenshots inlined
falcon x session report . --json      # the page's data as JSON
```

The page is one HTML file with no network requests. It has three tabs:

- **Overview**: call count and failures, tools used out of all 20, session length, screenshots and log errors. A "What Falcon found" section pulls numbers out of the results: score over time, lint and review issue counts, verify pass/fail, widget rebuilds, journey frames, reloads, generated tests and interactions. Workflow coverage shows each stage from the server instructions, with tools never called greyed out. A timeline shows every call by start time and duration.
- **Steps**: every call in order, filterable by text, stage or failures, with arguments, the result as a collapsible tree, and screenshots. Use <kbd>↑</kbd>/<kbd>↓</kbd> or <kbd>j</kbd>/<kbd>k</kbd> to move and <kbd>/</kbd> to search. `#steps/<n>` links to a call.
- **Screenshots**: every image from the session; click one to open its call.

The page takes its colours from the app it is about. Falcon reads the app's theme colour from `lib/` (`ColorScheme.fromSeed(seedColor:)`, `colorSchemeSeed:`, `ColorScheme(primary:)`, `primaryColor:` or `primarySwatch:`, written as `Colors.*`, `Color(0x…)`, `Color.fromARGB`/`fromRGBO` or a constant holding one) and derives the accent and tinted surfaces from it, in light and dark. The header shows the colour and the line it came from. With no theme colour found, the page uses Falcon's default palette.

### In Flutter DevTools

The `falcon_cli` package ships a DevTools extension that shows the same page as a **Falcon** tab:

1. `dart pub add dev:falcon_cli` in the app.
2. Open DevTools for the running app, click the extensions (puzzle) icon and enable `package:falcon_cli`. DevTools saves this in `devtools_options.yaml`.
3. Open the **Falcon** tab. It opens the newest session for the connected app's project and adds calls as the agent makes them. The dropdown switches between sessions; the arrow button opens the page in a browser.

The tab reads from a session server on `127.0.0.1`. `falcon-mcp` starts one while it records (first free port from 9187; its URL is in `session.json` as `server_url`). For sessions from earlier runs, start one yourself:

```bash
falcon x session serve .            # http://127.0.0.1:9187/ (first free port from 9187)
```

The server is read-only and loopback-only. It refuses requests whose `Host` is not a loopback name, sends CORS headers only to `localhost`/`127.0.0.1` origins (so other web pages cannot read the data), and lets only local pages frame the session page. The extension does not need a running app: recorded sessions open without one.

Set `FALCON_SESSION_LOG=0` to turn recording off, `FALCON_SESSION_DIR=<dir>` to write sessions somewhere else, or `FALCON_SESSION_SERVER=0` to record without starting the server. Recordings can contain source paths, app text and screenshots, so add `.falcon-data/` to `.gitignore` if you don't want them committed.

## Prompts and resources

`prompts/list` offers two workflows:

- `dev_loop` (argument `goal`, optional `path` and `device`): run the app,
  lint, reload, check logs, look at the screen and use the app until the goal
  is shown to work.
- `review_ai_code` (optional `path`, `base_ref`): lint the diff, explain and
  fix findings, and report the score.

`resources/list` offers `falcon://rules` (every rule with category, severity
and summary) and `falcon://session` (the app started by `run_app`). The
template `falcon://rules/{name}` returns one rule in full.

## Protocol

The server answers `initialize` with the client's protocol version when it
supports it (`2025-06-18`, `2025-03-26` or `2024-11-05`), otherwise the
newest. When a `tools/call` request carries `_meta.progressToken`, long tools
(`run_app`, `journey`, `verify`) send `notifications/progress`.

## Deprecation table

These names continue to work for one release. They are **not advertised** in
`tools/list` and will be removed in a future version.

| Old name               | New canonical name | Status                                                       |
|------------------------|--------------------|--------------------------------------------------------------|
| `falcon_check_file`    | `lint_file`        | Alias. Logs deprecation warning.                             |
| `falcon_analyze`       | `review`           | Alias. Logs deprecation warning.                             |
| `falcon_explain_rule`  | `explain`          | Alias. Logs deprecation warning.                             |
| `falcon_fix`           | `fix_safe`         | Alias. Logs deprecation warning.                             |
| `falcon_ai_score`      | `score`            | Alias. Logs deprecation warning.                             |
| `falcon_conventions`   | `conventions`      | Alias. Logs deprecation warning.                             |
| `falcon_provenance`    | _none_             | Reachable by old name only; no canonical replacement.        |

## Client setup

### Without an MCP client

`scripts/mcp_session.py` keeps one `falcon-mcp` running between shell commands,
which the running-app tools need, and saves the server's instructions:

```bash
scripts/mcp_session.py start --bin target/release/falcon-mcp
scripts/mcp_session.py call run_app '{"path": "/abs/path/to/app", "device": "macos"}'
scripts/mcp_session.py call interact '{"action": "tap", "find": {"key": "btn_1"}}'
scripts/mcp_session.py call stop_app
scripts/mcp_session.py stop
```

The session directory (`.falcon-mcp-session` by default) holds `init.json`
with the server instructions, `tools.json`, and `calls.log` with every call.

### Claude Code (`.mcp.json`)

Drop this at the root of your repo (or merge into an existing `.mcp.json`):

```json
{
  "mcpServers": {
    "falcon": {
      "command": "falcon-mcp",
      "args": [],
      "env": {}
    }
  }
}
```

Then in Claude Code, `falcon` will appear as an MCP server and the tools
above will be available as `mcp__falcon__lint_file`, `mcp__falcon__run_app`,
etc. Or add it from a terminal:

```bash
claude mcp add falcon -- falcon-mcp
```

### Cursor (`.mcp.json`)

Cursor uses the same `.mcp.json` shape. Place it at the project root:

```json
{
  "mcpServers": {
    "falcon": {
      "command": "falcon-mcp",
      "args": []
    }
  }
}
```

If `falcon-mcp` is not on PATH, point `command` at the absolute binary path
(e.g. `/usr/local/bin/falcon-mcp` or `target/release/falcon-mcp`).

### Agent-specific install docs

- [Cursor](install/cursor.md)
- [Claude Code](install/claude-code.md)
- [Cline](install/cline.md)

## Notes

- Transport is **stdio only**. There is no HTTP/WebSocket variant.
- The server name reported during `initialize` is `falcon`; the version
  matches the crate version.
- `cargo test --test mcp_tool_surface` exercises the locked 21-tool surface
  and deprecated aliases.
- `cargo test --test mcp_cache` exercises disk-backed `lint_file` cache reuse
  and invalidation.
- `cargo build --release --bin falcon-mcp && cargo bench --bench mcp_warm_cache`
  verifies the warm-cache MCP roundtrip budget on a 200-file fixture.
- Local MCP telemetry is opt-in and documented in [Telemetry](telemetry.md).
