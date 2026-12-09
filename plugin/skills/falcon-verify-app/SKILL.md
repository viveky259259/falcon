---
name: falcon-verify-app
description: "Use to run a Flutter app and check it on a device, simulator, emulator or desktop: 'run the app', 'try it', 'does X work', reproducing a crash or bug on iOS or Android, taking a screenshot, proving a flow works. Drives the app by widget key with Falcon and keeps evidence: screen changes, logs, screenshots, integration tests."
---

# Drive and verify a Flutter app with Falcon

## Pick the device

`flutter devices` lists ids. Use exactly one: an iOS simulator UDID, an Android id such as `emulator-5554`, `macos`, `chrome`, or `flutter-tester` for a headless run. If a device is running someone else's `flutter run`, use another; two drivers on one app interfere. Two `flutter run`s of the same app id on one simulator replace each other's install.

## Start, read, act

- `preflight {path}` first: whether the SDK, a device and an app are ready, the current route and errors since the last reload, with next steps. It takes no screenshot.
- `run_app {path, device}` builds and launches (iOS takes about 30 s). Calling it again for the same project returns the running app and ignores `device`: check the returned `device` is the one you chose, or `stop_app` first to switch.
- `run_app {path, device, permissions}` with a list such as camera and photos grants those permissions up front on an Android device or iOS simulator, so a system prompt doesn't block the flow.
- `widget_tree` (`mode: "visible"`) lists on-screen elements with label, key and rect. Prefer finding widgets by `key`, then `text`, then `tooltip`; `type` alone usually matches several.
- `interact` acts: `tap`, `long_press`, `type` (with `text`, optional `submit`), `scroll` (`find` to bring a widget into view through lazy lists, or `dx`/`dy`, optional `within`), `back`, `wait` (for a widget to appear, or `gone: true`).
- A whole flow in one call: `{"action": "steps", "steps": [{"action": "tap", "find": {"key": "btn_1"}}, ...]}`. Each step waits for its frame; the screen settles once at the end.
- Results default to `screen: "changes"`: `appeared`, `disappeared`, and `changed` (keyed widgets whose text changed, e.g. `{"key": "display", "before": "0", "after": "15"}`). Ask for `screen: "full"` only when you need every element.
- An ambiguous `find` is refused with the candidates listed. Pick one with `index` (its `match_index`), never by guessing coordinates.
- A result with `warning` means the app is not drawing frames (window hidden, screen locked, app paused): the read may be stale. Bring the app to the foreground and read again before concluding anything.
- Results that arrive later (network replies, timers) need `{"action": "wait", "find": {...}}`.
- A check with assertions and one pass/fail report: `run_flow {steps: [...]}` with `tap`, `type`, `wait_for`, `assert_visible`, `assert_text` and `screenshot` steps. A failed step returns near matches and a screenshot. In CI, `falcon flow run <file> --attach <uri> --junit out.xml`.
- Deep links: `deep_link {uri}` with the app running (warm), and again with `cold: true`, which stops the app so the link launches it and then re-attaches; add `expect_route` to get `matched`. Warm and cold often differ: a cold link can land before sign-in or state is ready, so check `errors` and `screen` as well as `route_after`. Works on Android and a booted iOS simulator; the first custom-scheme link on a simulator may wait on an "Open in app?" prompt that needs one tap. In a flow: `{"deeplink": {"uri": "...", "cold": true, "expect_route": "/details"}}` fails the step on another route.
- Process death (Android): put the app on the screen to check, type into its fields, then `simulate_process_death {path}`. `restored_route` and `lost` show whether state restoration (`restorationScopeId`, `RestorationMixin`) brought the route and the typed text back. On the iOS simulator it is refused, not faked.
- Edge cases from the backend without changing the app: `mock_api {action: "start", rules: [...]}` (empty lists, huge lists, 500s, delays), then look at the screen; `mock_api {action: "stop"}` when done.

## Evidence

- `logs {errors_only: true}` after every flow; `lines: []` is the evidence of no errors.
- `screenshot`: check its `note`. After an action that may open a system dialog (permissions, photo picker, sign-in, share sheet), use `screenshot {source: "auto"}`: it returns the device's own capture when something native covers the app.
- `screenshot` without `source`: `method: "inspector"` or `"rasterizer"` shows the Flutter surface only, without the status bar. Good for layout, not a device capture.
- `tree_diff {steps: [...]}`: which widgets and texts changed across a flow.
- `journey {duration_secs, interval_secs, steps: [...]}`: screenshots of each distinct screen with heap and dropped frames; the steps' result is in `acted`.
- `verify {path, target, device}` runs one `integration_test/` file on that exact device and writes pass/fail, device details and logs to a new directory. It is the evidence that survives the session; checks done by hand with `interact` do not.
- `generate_report {out}` writes the session's calls, results and screenshots as one HTML page to attach to the pull request.

## Hot reload

`reload` recompiles changed files and reports compile errors. `full_restart: true` resets state (and reinstalls Falcon's in-app helper automatically). A `hint` about 0 libraries means the edit was not picked up: check the file is saved and inside this app's `path`.

## Clean up

`stop_app` when finished. Stop only processes you started; leave other sessions' `flutter run`, simulators and emulators alone.

## Report

Name the device, each flow and its steps, the `changed` values that prove the result, errors from logs, the screenshot or journey paths, and the verify output directory. Say what was not verified (a platform not run, a flow without an integration test).
