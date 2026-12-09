# MCP and LSP performance

`python3 evals/perf/perf.py --bin <folder with falcon-mcp and falcon-lsp> --out perf.json [--runtime]`, on an M-series Mac, release builds. The corpus is the calculator fixture, a 2,000-line file made from it, and a generated 200-file project. Runtime tools were measured on `flutter-tester` (headless), which is several times slower than a real device: the same 6-tap `interact` batch takes 0.22 s on macOS.

| Server | Measurement | Before | After |
|---|---|---|---|
| mcp | `initialize` | 3.3 ms | 3.6 ms |
| mcp | `tools_list_ms` | 0.2 | 0.2 |
| mcp | `lint_file_small_cold_ms` | 14.7 | 15.5 |
| mcp | `lint_file_small_warm` | 0.1 ms | 0.2 ms |
| mcp | `lint_file_large_cold_ms` | 85.5 | 91.8 |
| mcp | `lint_file_large_warm` | 0.2 ms | 0.2 ms |
| mcp | `review_calc` | 120.4 ms | 126.4 ms |
| mcp | `score_calc` | 120.1 ms | 126.8 ms |
| mcp | `review_big200` | 938.5 ms | 897.6 ms |
| mcp | `score_big200` | 892.3 ms | 886.6 ms |
| lsp | `initialize_ms` | 4.7 | 5.4 |
| lsp | `open_small_to_diagnostics_ms` | 12.3 | 13.4 |
| lsp | `typing_small` | analyses_published=20, last_keystroke_to_final_diagnostics_ms=-25.4 | analyses_published=19, last_keystroke_to_final_diagnostics_ms=-12.7 |
| lsp | `open_large_to_diagnostics_ms` | 103.1 | 94.4 |
| lsp | `typing_large` | analyses_published=20, last_keystroke_to_final_diagnostics_ms=175.3 | analyses_published=1, last_keystroke_to_final_diagnostics_ms=169.1 |
| lsp | `open_200_files_to_last_diagnostics_ms` | 1787.5 | 1606.5 |
| lsp | `rss_mb_200_files_open` | 17.2 | 20.0 |
| lsp | `exit_after_shutdown_secs` | None | 0.53 |

## What changed (LSP)

- **Adaptive debounce.** Editors send the whole document on every keystroke, and the server analysed every version. An edit now waits as long as the document's last analysis took (capped at 150 ms): a small file is still analysed at once, and a burst of 20 keystrokes on a 2,000-line file costs 1 analysis instead of 20, with the same final latency. A result for a superseded version is never published.
- **Rule registry built once per configuration**, not on every analysis, and analysis runs on a blocking thread instead of an async worker.
- **Exit.** The server never exited after `shutdown` and `exit` (tower-lsp stops only when stdin closes), so a client that waited hung. It now exits half a second after answering `shutdown`.

MCP needed no change: startup is about 3 ms, warm `lint_file` 0.1 ms, `review` and `score` under a second on 200 files.
