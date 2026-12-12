## 0.8.1

- Updated the CLI wrapper to Falcon 0.8.1.
- The wrapper no longer runs another tool's `falcon`. In each folder it searches it runs `falcon-flutter` if present (installed by Falcon releases after 0.8.0), else `falcon` only with `falcon-mcp` beside it, and otherwise keeps looking. If it finds only another tool's `falcon` (such as Dart Falcon's), it names it in the error.
- Also installs the `falcon-flutter` command.

## 0.8.0

- Updated the CLI wrapper to Falcon 0.8.0.
- JSON reports start with `schema_version`, `kind` and `falcon_version`, and unknown `falcon.yaml` keys and rule names are reported (errors with `FALCON_STRICT_CONFIG=1`).
- `falcon-lsp` works with the VS Code extension's language client and debounces analysis while typing.
- Ships a Flutter DevTools extension: add `falcon_cli` as a dev dependency and enable it in DevTools to get a **Falcon** tab. It shows each step an agent took through `falcon-mcp` (arguments, results, timing, screenshots), live while the agent works, and past sessions via `falcon x session serve`.

## 0.7.0

- Updated the CLI wrapper to Falcon 0.7.0.
- The wrapper no longer starts itself when its own `falcon` command comes first on `PATH`; it skips the pub cache, looks in `$FALCON_BIN`, `~/.local/bin` and `~/.cargo/bin` first, streams output as it is printed, and works on Windows (it used `which`).
- `falcon-mcp` can run, reload and drive the app (macOS desktop and iOS simulator tested).
- `falcon score` no longer calls a project with a hardcoded credential production ready.

## 0.6.0

- Updated the CLI wrapper to Falcon 0.6.0.
- Added project source graphs and Flutter environment diagnostics.
- Fixed analysis, HTTP, editor and CI integration contracts.

## 0.5.1

- Fresh release after the v0.5.0 tag was created before master finished syncing
- Includes the Falcon 0.5.0 navigation graph release plus latest CLI dispatch and preflight integrations
- 61 lint rules, 90+ commands

## 0.5.0

- Updated to Falcon 0.5.0
- Added the Flutter navigation graph analysis API
- 61 lint rules, 90+ commands

## 0.4.0

- Updated to Falcon 0.4.0
- 55 lint rules, 93 commands

## 0.3.0

- Updated to Falcon 0.3.0
- 55 lint rules, 93 commands

## 0.2.0

- Enterprise HTML reports with dashboard layout, charts, and dark/light theme
- Project properties from pubspec.yaml in report header
- Level of Concern breakdown across 8 categories
- Test coverage section mapping source to test files
- Branch comparison: `falcon x compare-branches --base main --branch dev`
- Report history with auto-save after every analysis
- `falcon x history` to view stored runs
- `falcon x compare-reports --run1 N --run2 M` for run comparison
- Self-update: `falcon x update` / `falcon x update --version X`
- Rich console icons for improved UX
- 61+ lint rules, 470+ tests

## 0.1.0

- Initial release
- Dart wrapper for the Falcon Rust-powered CLI
- Delegates to `falcon` binary on PATH or in `~/.cargo/bin/`
- Supports all Falcon commands
