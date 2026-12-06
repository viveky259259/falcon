# Project data

Falcon keeps everything it knows about a project inside that project, in `.falcon-data/`. One Falcon (the CLI, `falcon-mcp`, `falcon-lsp`) can serve many projects at once, and none of them depends on a Falcon process remembering anything: a restarted server, a second agent session or a teammate finds it all in the folder.

| Path | What | Version control |
|---|---|---|
| `sessions/<id>/` | Recorded MCP sessions: every tool call, result and screenshot (`falcon x session report .`) | ignored by default |
| `runtime/app.json` | The app a `falcon-mcp` is running for this project: VM Service URI, device, owning server | ignored |
| `cache/mcp/` | `lint_file` results keyed by file content | ignored |
| `project-graph.json` | The project graph from the last `falcon check` | your choice |
| `history.json`, `*-history.json` | Score, perf, fix and suppression history | your choice |

The folder gets a `README.md` and a `.gitignore` (for `cache/` and `runtime/`) the first time Falcon writes to it. Commit the rest if your team wants shared history.

## Several projects

- `run_app` starts one app per project. A second project's `run_app` starts alongside the first instead of being refused.
- Runtime tools (`interact`, `widget_tree`, `reload`, `logs`, `stop_app`, …) take `path` to pick the project. With one app running, `path` can be left out; with several, a call without it is refused and lists the projects.
- While an app runs, `runtime/app.json` records how to reach it. Any other Falcon process asked about that project (`path`) attaches through it, so a second agent session can drive the same app. The record is removed when the app stops, and ignored once its server has exited.
- `lint_file`'s cache lives in the file's project, so projects never share cache entries. `FALCON_MCP_CACHE_DIR` still overrides it.
