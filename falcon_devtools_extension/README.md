# falcon_devtools_extension

Source of the **Falcon** tab in Flutter DevTools, shipped inside the
[`falcon_cli`](../falcon-dart) package. It finds Falcon session servers on
127.0.0.1 (ports 9187–9196), lists the sessions `falcon-mcp` recorded, and
shows the session page (the one `falcon x session report` writes) in live mode.

Build it into `falcon-dart/extension/devtools/build/` (gitignored, published
via `.pubignore`) before publishing `falcon_cli`:

```bash
scripts/build_devtools_extension.sh
```

Run the tests with `flutter test`, and the screen's widget test, which needs a
browser, with `flutter test --platform chrome`. See [docs/mcp.md](../docs/mcp.md#in-flutter-devtools).
