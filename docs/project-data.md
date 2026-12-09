# Project data

Falcon keeps everything it knows about a project inside that project, in `.falcon-data/`. One Falcon (the CLI, `falcon-mcp`, `falcon-lsp`) can serve many projects at once, and none of them depends on a Falcon process remembering anything: a restarted server, a second agent session or a teammate finds it all in the folder.

| Path | What | Version control |
|---|---|---|
| `sessions/<id>/` | Recorded MCP sessions: every tool call, result and screenshot (`falcon x session report .`) | ignored by default |
| `runtime/app.json` | The app a `falcon-mcp` is running for this project: VM Service URI, device, owning server | ignored |
| `cache/mcp/` | `lint_file` results keyed by file content | ignored |
| `outputs/screenshots/`, `outputs/journeys/`, `outputs/verify/`, `outputs/reports/` | What Falcon produced: MCP screenshots, journeys and verify evidence, and `falcon check` file reports (HTML, SARIF, …) when no `-o` is given | ignored |
| `outputs/index.jsonl` | One line per output: kind, path, time, which tool made it | ignored |
| `project-graph.json` | The project graph from the last `falcon check` | your choice |
| `history.json`, `*-history.json` | Score, perf, fix and suppression history | your choice |

The folder gets a `README.md` and a `.gitignore` (for `cache/`, `runtime/` and `outputs/`) the first time Falcon writes to it. Commit the rest if your team wants shared history.

## Several projects

- `run_app` starts one app per project. A second project's `run_app` starts alongside the first instead of being refused.
- Runtime tools (`interact`, `widget_tree`, `reload`, `logs`, `stop_app`, …) take `path` to pick the project. With one app running, `path` can be left out; with several, a call without it is refused and lists the projects.
- While an app runs, `runtime/app.json` records how to reach it. Any other Falcon process asked about that project (`path`) attaches through it, so a second agent session can drive the same app. The record is removed when the app stops, and ignored once its server has exited. Writes and removals hold a lock (`runtime/app.json.lock`), so one server never removes a record another just wrote.
- `lint_file`'s cache lives in the file's project, so projects never share cache entries. `FALCON_MCP_CACHE_DIR` still overrides it.

## Outputs

Every output is named `<UTC timestamp>-<label>`, so a folder lists oldest to newest. Falcon keeps the newest 200 screenshots, 30 journeys, 30 verify runs and 50 reports and deletes older ones as new ones arrive. Only outputs Falcon placed itself are deleted, as `outputs/index.jsonl` records them: a path you passed (`out`, `output_dir`, `-o`) is never pruned, nor is a folder that holds one, and an output is only deleted while it holds exactly what Falcon recorded (anything added or changed in it later keeps it). A path you pass inside `.falcon-data` is recorded before anything is written to it; if it can't be recorded, Falcon refuses to write there rather than leave it unprotected. If `outputs/index.jsonl` ever holds a line that isn't a whole record (an interrupted write), nothing is pruned until that line is fixed or removed, since it may have been a pin; `falcon x outputs prune` names the line.

```bash
falcon x outputs list .                    # newest first: kind, tool, path
falcon x outputs list . --kind verify --json
falcon x outputs prune . --keep 10         # per kind
```

An explicit `out` / `output_dir` (MCP) or `-o` (CLI) still writes exactly where you say. Files outside any Flutter project fall back to the system temp folder.
