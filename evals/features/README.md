# 50-feature benchmark

How well does an agent with Falcon keep a growing Flutter app correct, accessible, consistent and lean? One calculator app grows through 50 features, each a realistic user request built by Claude Code with the Falcon plugin (skills and `falcon-mcp`), and the app is measured after every feature. Results: [RESULTS.md](RESULTS.md).

## Features

[`features.json`](features.json), written by [`make_features.py`](make_features.py): arithmetic and entry (%, ±, ⌫, rounding, x², √, 1/x, xʸ, mod, π, CE, repeated =, input limit, 00, expression line), memory (M+, M−, MC, indicator), history (list, recall, clear, limit, undo), settings (screen, dark mode, decimal places, thousands separators, persistence with shared_preferences, long-press clear), scientific mode (sin, cos, tan, log, ln, n!, ∛, random, e), keyboard and clipboard (keys, backspace/escape, copy, paste), networking (currency converter over HTTP behind a `RatesService`, offline handling, caching), and layout and locale (semantic labels, comma decimals, landscape). Each request names the widget keys it needs, so it can be tested.

## What is measured after each feature

| Area | How |
|---|---|
| Acceptance | The feature's hidden widget test ([`hidden/`](hidden)), copied in only after the agent finishes |
| Regressions | Every earlier feature's hidden test still passes |
| Accessibility | Flutter's `meetsGuideline` for text contrast, Android and iOS tap targets and labelled tap targets, plus 200% text without overflow ([`hidden/zz_a11y_test.dart`](hidden/zz_a11y_test.dart)) |
| Static quality | `falcon check` findings by severity, `falcon score`, `flutter analyze` errors |
| Design uniformity | Hard-coded colours, font sizes and paddings outside a theme file, against theme references |
| Architecture | Files in `lib/`, lines, the largest file |
| Memory and network | Every 5 features (and 42–44): the app runs on macOS, a fixed flow is driven 3 times, then heap after a forced GC; network requests during a flow, against a local mock rates server on `127.0.0.1:8765` |
| Agent | Cost, turns, time, Falcon tool calls and which tools, skills loaded |

## Run

```bash
cargo build --release --bin falcon --bin falcon-mcp
python3 evals/features/run_features.py --app /path/to/calc-with-macos --mcp target/release/falcon-mcp \
    --falcon target/release/falcon --out /tmp/feat-run            # all 50; --from/--to for a range
python3 evals/features/report.py /tmp/feat-run/results.jsonl > evals/features/RESULTS.md
```

The app evolves in `<out>/app` (a git repository with one commit per feature), so a run can be resumed with `--from`. Needs Flutter on macOS and the `claude` CLI; the agent loads the plugin from `plugin/` (the Falcon skills, added by [#77](https://github.com/viveky259259/falcon/pull/77); run from a checkout that has it). A feature costs about $0.20 and a minute of agent time, plus a minute of measurement.
