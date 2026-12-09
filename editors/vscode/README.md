# Falcon for VS Code

Rust-powered static analysis for Flutter and Dart projects: diagnostics as you
type, quick fixes, and a code quality score for your project.

## Features

- **Diagnostics as you type**: findings update about 0.15 s after you stop
  typing, plus analysis time (under 0.1 s for a 2,000-line file on an Apple
  M5 Max)
- **Rules for Dart, Flutter, Riverpod, BLoC, Equatable and security**, such as
  hardcoded credentials and `print` left in production code
- **Quick fixes**: one-click fixes, or suppress a rule for a line or a file
- **Fix All**: apply every auto-fixable fix in open files
- **Auto-fix on save**: opt-in
- **Status bar**: issue counts at a glance
- **Score lens**: the Falcon score at the top of each Dart file, with the change
  since the previous save
- **Chat participant**: ask `@falcon` about score changes and rules (VS Code
  chat, where available)

## Requirements

The extension runs the Falcon language server (`falcon-lsp`) and CLI
(`falcon`), version 0.7.0 or later. Install them with either:

```bash
npm install -g falcon-flutter     # prebuilt binaries, no Rust needed
cargo install falcon-flutter      # build from source
```

The extension looks for `falcon-lsp` on your `PATH`. To use a different copy,
set `falcon.executablePath`.

Scoring a single Dart file opened without a workspace folder needs falcon
0.8.0 or later. With 0.7.0 the score lens shows "Falcon score unavailable" in
that case; with a workspace folder open it works on 0.7.0 too.

## Extension Settings

| Setting | Default | Description |
|---------|---------|-------------|
| `falcon.enable` | `true` | Enable Falcon analysis |
| `falcon.autoFixOnSave` | `false` | Apply fixes on save |
| `falcon.executablePath` | `""` | Path to falcon-lsp binary |
| `falcon.showStatusBar` | `true` | Show issue counts |
| `falcon.deferToAnalyzer` | `true` | Suppress Falcon diagnostics on lines the Dart analyzer already flagged |
| `falcon.quietMode` | `false` | Suppress Falcon info- and hint-level diagnostics |
| `falcon.scoreLens.enabled` | `true` | Show file-header score and save-to-save delta |

## Coexistence with Dart-Code

Falcon is designed to live alongside the official [Dart-Code](https://marketplace.visualstudio.com/items?itemName=Dart-Code.dart-code) extension without producing duplicate squiggles. Every Falcon diagnostic is namespaced with `source: "falcon"` and `code: "falcon/<rule-id>"`, and by default Falcon **defers to the Dart analyzer**: if Dart-Code has already published a diagnostic on a given line, Falcon will suppress its own diagnostic on that same line. To disable this and see every Falcon finding regardless of analyzer overlap, set `falcon.deferToAnalyzer` to `false` in your settings. Use `falcon.quietMode` to additionally hide Falcon's info- and hint-level diagnostics.

On the very first publish for a file, Dart diagnostics may not be visible yet, so overlap suppression can lag briefly before self-correcting on subsequent publishes.

## Commands

- **Falcon: Analyze Workspace** — re-analyze all open files
- **Falcon: Quick Fix** — apply preferred safe Falcon fixes at the cursor
- **Falcon: Fix All Auto-fixable Issues** — apply all auto-fixable fixes in open files
- **Falcon: Restart Language Server** — restart the LSP server
- **Falcon: Show Output** — open the Falcon output channel
