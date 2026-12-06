---
name: falcon-dev-loop
description: Build or change a Flutter feature with Falcon checking every step, from matching the project's conventions to a passing integration test on a device. Use when writing or editing Flutter/Dart code in a project that has the Falcon MCP tools or CLI, especially code an agent generated.
---

# Build a Flutter feature with Falcon

Falcon is a loop, not a final check. Each step leaves evidence the next one relies on, and the report at the end quotes it. Tool names are MCP tools; CLI equivalents are in brackets.

## 1. Before writing code

- `conventions {path}` [`falcon x conventions <path>`]: state management, naming, structure, imports. Match them; don't introduce a second state-management style.
- Give new widgets a `ValueKey` on everything a test or `interact` will touch (buttons, fields, the result text). Keys make the app drivable without guessing.

## 2. After every edit

- `lint_file {file_path}` on each changed file, or `lint_diff {path, base_ref}` for everything changed against a ref.
- A finding you believe is wrong: `explain {rule}` first. If the rule's own explanation excludes the case, leave it and say so in the report with the rule and the reason. Don't silence it with `// ignore` unless the user wants that.
- `fix_safe {path}` previews mechanical fixes. Apply the ones that are right, then lint again.
- Info-level style findings (identifier length, magic numbers, trailing commas) are taste. Fix them when cheap; never let them crowd out warnings and errors.

## 3. Before calling the code done

- `review {path, preset: "ai-generated"}` [`falcon check <path> --preset ai-generated`] for the whole project.
- `score {path}` [`falcon score <path> --json`]: report the overall number and the weakest dimension. Its findings say what was scored.

## 4. In the running app

Follow `falcon-verify-app` for the details. In short:

- `run_app {path, device}`; device is an id from `flutter devices` (an iOS simulator UDID, `emulator-5554`, `macos`, `chrome`).
- `reload` after each edit; `full_restart: true` when state must reset. If reload says 0 libraries changed, read its `hint` before assuming the edit is live.
- Drive the feature with `interact`, a whole flow in one call with `action: "steps"`. Read `changed` (keyed text before/after) to confirm the result.
- `logs {errors_only: true}` after each flow. Any Flutter error block is a bug to fix, not noise.
- `app_metrics {kind: "rebuilds", steps: [...]}` with the main flow: a widget rebuilt on every unrelated tap is a finding (see `falcon-performance`).
- `stop_app` when finished. Never kill `flutter run` or simulator processes you did not start.

## 5. Leave tests behind

- `generate_tests {path, kind: "unit" | "golden", write: true}` for scaffolding. It never overwrites; read what it wrote and make it pass under `flutter test`.
- Turn every flow you checked by hand into an integration test under `integration_test/`, then `verify {path, target, device}` [`falcon x verify <path> --target ... --device ...`] to run it on that exact device and keep the evidence.

## Report

A finished change reports:

- lint and review results: what was fixed, and what was knowingly left, with rule and reason
- the score and its weakest dimension
- each flow checked, how (interact steps, verify), and the result
- errors seen in logs (or "none")
- metrics that matter for the change (rebuilds, memory with `gc`)
- tests added, and where the verify evidence is
