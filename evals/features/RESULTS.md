# 50-feature benchmark: results

One calculator app grew through 50 features, each built by Claude Code (Sonnet 5.5) with the Falcon plugin's skills and `falcon-mcp`, and measured after every feature. Method: [README](README.md).

## Summary

| | |
|---|---|
| Features accepted (hidden test passed) | **50/50** |
| Features that broke an earlier feature | **0** |
| Accessibility checks passing after the last feature | 5/5 (contrast, Android and iOS tap targets, labels, 200% text) |
| Falcon score | 98 → 92 |
| Falcon findings (error / warning / info) | 0/1/3 → 0/42/103 |
| `flutter analyze` errors after the last feature | 0 |
| Code | 250 → 1401 lines in 2 file(s); largest `lib/main.dart` 1314 lines |
| Hard-coded colours / font sizes / paddings outside a theme | 2 / 1 / 3 (theme references: 12) |
| Heap after GC (macOS, debug, fixed flow) | 71.0 MB (#1) → 84.1 MB (#50) |
| Flutter exceptions during the flows | 0 |
| Network per flow, once the converter exists (#42 on) | #42: 1 seen by Falcon / 1 at the server; #43: 1 seen by Falcon / 1 at the server; #44: 1 seen by Falcon / 1 at the server; #45: 1 seen by Falcon / 1 at the server; #50: 1 seen by Falcon / 1 at the server |
| Agent cost | $12.23 total, $0.23 median per feature |
| Agent time | 46 min total, 50 s median per feature |
| Falcon tool calls | 321 total, 6 median per feature; `falcon-dev-loop` loaded for 50/50 features |
| Falcon tools used (features using each) | `lint_file` 46, `interact` 34, `run_app` 34, `stop_app` 34, `logs` 33, `conventions` 23, `reload` 12, `verify` 5, `review` 5, `score` 5, `screenshot` 4, `widget_tree` 3 |

## Per feature

| # | Feature | Accepted | Regressions | a11y | Score | Warnings | Lines | Falcon calls | Cost | Time | Heap MB |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `f01_percent` | ✓ |  | 5/5 | 98 | 1 | 250 | 3 | $0.21 | 81s | 71.0 |
| 2 | `f02_sign` | ✓ |  | 5/5 | 98 | 1 | 260 | 8 | $0.23 | 93s |  |
| 3 | `f03_backspace` | ✓ |  | 5/5 | 98 | 1 | 263 | 8 | $0.21 | 55s |  |
| 4 | `f04_precision` | ✓ |  | 5/5 | 97 | 2 | 263 | 0 | $0.16 | 35s |  |
| 5 | `f05_square` | ✓ |  | 5/5 | 97 | 2 | 279 | 12 | $0.23 | 54s | 71.5 |
| 6 | `f06_sqrt` | ✓ |  | 5/5 | 97 | 2 | 290 | 9 | $0.19 | 43s |  |
| 7 | `f07_reciprocal` | ✓ |  | 5/5 | 97 | 2 | 299 | 9 | $0.19 | 45s |  |
| 8 | `f08_power` | ✓ |  | 5/5 | 97 | 2 | 302 | 5 | $0.16 | 37s |  |
| 9 | `f09_mod` | ✓ |  | 5/5 | 97 | 2 | 305 | 6 | $0.18 | 40s |  |
| 10 | `f10_pi` | ✓ |  | 5/5 | 97 | 2 | 301 | 10 | $0.20 | 54s | 73.0 |
| 11 | `f11_clear_entry` | ✓ |  | 5/5 | 97 | 2 | 308 | 6 | $0.18 | 74s |  |
| 12 | `f12_repeat_equals` | ✓ |  | 5/5 | 98 | 2 | 330 | 8 | $0.23 | 61s |  |
| 13 | `f13_input_limit` | ✓ |  | 5/5 | 98 | 2 | 331 | 1 | $0.15 | 30s |  |
| 14 | `f14_double_zero` | ✓ |  | 5/5 | 98 | 2 | 338 | 7 | $0.17 | 35s |  |
| 15 | `f15_expression` | ✓ |  | 5/5 | 98 | 2 | 378 | 10 | $0.26 | 61s | 74.0 |
| 16 | `f16_memory_add` | ✓ |  | 5/5 | 98 | 2 | 398 | 7 | $0.19 | 41s |  |
| 17 | `f17_memory_subtract` | ✓ |  | 5/5 | 98 | 2 | 418 | 23 | $0.38 | 95s |  |
| 18 | `f18_memory_clear` | ✓ |  | 5/5 | 98 | 2 | 423 | 2 | $0.17 | 29s |  |
| 19 | `f19_memory_indicator` | ✓ |  | 5/5 | 98 | 2 | 446 | 11 | $0.23 | 49s |  |
| 20 | `f20_history` | ✓ |  | 5/5 | 98 | 2 | 486 | 1 | $0.18 | 35s | 74.9 |
| 21 | `f21_history_recall` | ✓ |  | 5/5 | 98 | 2 | 498 | 12 | $0.28 | 57s |  |
| 22 | `f22_history_clear` | ✓ |  | 5/5 | 98 | 2 | 504 | 6 | $0.20 | 38s |  |
| 23 | `f23_history_limit` | ✓ |  | 5/5 | 98 | 2 | 504 | 2 | $0.17 | 25s |  |
| 24 | `f24_undo` | ✓ |  | 5/5 | 98 | 2 | 569 | 10 | $0.25 | 56s |  |
| 25 | `f25_settings` | ✓ |  | 5/5 | 98 | 2 | 599 | 5 | $0.19 | 35s | 76.7 |
| 26 | `f26_dark_mode` | ✓ |  | 5/5 | 98 | 8 | 656 | 11 | $0.26 | 49s |  |
| 27 | `f27_decimals_setting` | ✓ |  | 5/5 | 98 | 12 | 687 | 11 | $0.31 | 70s |  |
| 28 | `f28_separators` | ✓ |  | 5/5 | 98 | 17 | 744 | 5 | $0.30 | 66s |  |
| 29 | `f29_persist_settings` | ✓ |  | 5/5 | 95 | 22 | 807 | 10 | $0.41 | 97s |  |
| 30 | `f30_long_press_clear` | ✓ |  | 5/5 | 94 | 24 | 832 | 2 | $0.22 | 40s | 79.5 |
| 31 | `f31_scientific_mode` | ✓ |  | 5/5 | 94 | 24 | 866 | 9 | $0.29 | 58s |  |
| 32 | `f32_sin` | ✓ |  | 5/5 | 94 | 24 | 866 | 0 | $0.19 | 33s |  |
| 33 | `f33_cos` | ✓ |  | 5/5 | 94 | 24 | 877 | 1 | $0.19 | 33s |  |
| 34 | `f34_tan` | ✓ |  | 5/5 | 94 | 24 | 892 | 6 | $0.22 | 48s |  |
| 35 | `f35_log` | ✓ |  | 5/5 | 94 | 24 | 907 | 6 | $0.24 | 54s | 81.6 |
| 36 | `f36_ln` | ✓ |  | 5/5 | 95 | 24 | 922 | 8 | $0.24 | 55s |  |
| 37 | `f37_factorial` | ✓ |  | 5/5 | 95 | 24 | 942 | 9 | $0.28 | 63s |  |
| 38 | `f38_keyboard` | ✓ |  | 5/5 | 94 | 25 | 1003 | 9 | $0.34 | 65s |  |
| 39 | `f39_keyboard_edit` | ✓ |  | 5/5 | 95 | 25 | 1015 | 8 | $0.28 | 52s |  |
| 40 | `f40_copy` | ✓ |  | 5/5 | 95 | 25 | 1034 | 8 | $0.27 | 49s | 82.0 |
| 41 | `f41_paste` | ✓ |  | 5/5 | 95 | 25 | 1059 | 3 | $0.26 | 61s |  |
| 42 | `f42_currency` | ✓ |  | 5/5 | 93 | 26 | 1199 | 10 | $0.48 | 152s | 82.4 |
| 43 | `f43_offline` | ✓ |  | 5/5 | 93 | 26 | 1199 | 2 | $0.24 | 33s | 82.8 |
| 44 | `f44_rates_cache` | ✓ |  | 5/5 | 92 | 36 | 1256 | 4 | $0.33 | 72s | 82.4 |
| 45 | `f45_semantics` | ✓ |  | 5/5 | 93 | 36 | 1271 | 0 | $0.23 | 41s | 82.8 |
| 46 | `f46_cube_root` | ✓ |  | 5/5 | 93 | 36 | 1283 | 2 | $0.24 | 43s |  |
| 47 | `f47_random` | ✓ |  | 5/5 | 93 | 36 | 1292 | 0 | $0.18 | 37s |  |
| 48 | `f48_comma_decimal` | ✓ |  | 5/5 | 92 | 42 | 1348 | 6 | $0.44 | 109s |  |
| 49 | `f49_landscape` | ✓ |  | 5/5 | 92 | 42 | 1390 | 5 | $0.37 | 75s |  |
| 50 | `f50_e` | ✓ |  | 5/5 | 92 | 42 | 1401 | 5 | $0.23 | 45s | 84.1 |

## What the run found

Written by hand from the run above (raw data: [`runs/2026-12-06.jsonl`](runs/2026-12-06.jsonl)).

- **The app held up.** All 50 hidden tests passed when each feature landed, no feature broke an earlier one, every accessibility check passed after every feature, `flutter analyze` stayed at 0 errors, the flows threw no Flutter exceptions, and the converter made exactly one request per flow (the cache and offline features didn't add any).
- **Falcon's warnings were mostly false.** Warnings grew from 1 to 42, but 33 of them are false positives in two rules, which is why the agent rightly left them:
  - `avoid-public-notifier-properties` (27): fires on `State` and `StatefulWidget` classes that only hold a `ValueNotifier`, naming `final` constructor fields, `widget` and `key` as "public mutable properties".
  - `avoid-unawaited-futures` (6): flags synchronous calls (`super.initState()`, `prefs.getBool(...)`, a `void _save()`, `_clock()`). The newest rule code (#82) still flags 5.

  The real ones are 7 long functions (4 in `lib/`, `build` at 106 lines; 3 test `main`s), one long parameter list and one broad `catch`.
- **Structure drifted, and nothing flagged it.** `lib/main.dart` grew to 1,314 lines holding the app, three pages and the settings model; only the rates service was split out. Falcon has no rule on file size or classes per file, so no check pushed a split.
- **Falcon was used on almost every feature.** `falcon-dev-loop` loaded for 50/50 features and the agent linted with Falcon on 46. It made no Falcon call on 4 small ones (#4 precision, #32 sin, #45 semantic labels, #47 random), each done in under 45 s. It ran the app (`run_app`, `interact`, `logs`) on 34 and ran `verify` on 5.
- **Memory grew slowly and steadily** with the code: heap after GC (debug, macOS, same flow) went 71.0 MB at #1, 74.9 at #20, 82.0 at #40, 84.1 at #50, with no jump at any single feature.
