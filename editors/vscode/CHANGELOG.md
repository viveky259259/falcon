# Changelog

## 0.1.0

First public release.

- Diagnostics from the Falcon language server (`falcon-lsp`) as you type, labelled
  `falcon/<rule-id>` in the Problems panel.
- Quick fixes, including suppressing a rule for a line or a whole file.
- **Falcon: Fix All Auto-fixable Issues**, **Falcon: Analyze Workspace**,
  **Falcon: Quick Fix**, **Falcon: Restart Language Server** and
  **Falcon: Show Output** commands.
- Score lens: the Falcon score at the top of each Dart file, with the change since
  the previous save.
- `@falcon` chat participant for score changes and rule explanations, where VS Code
  chat is available.
- Works alongside Dart-Code: by default, Falcon hides its own diagnostic on a line
  the Dart analyzer already flagged (`falcon.deferToAnalyzer`).
- Works with falcon 0.7.0 and later.
