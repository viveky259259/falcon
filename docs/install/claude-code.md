# Claude Code MCP Install

Falcon runs in Claude Code through `.mcp.json`. Install a Falcon release so
`falcon-mcp` is available on `PATH`, then add this at the root of the Flutter
repo:

```json
{
  "mcpServers": {
    "falcon": {
      "command": "falcon-mcp",
      "args": [],
      "env": {}
    }
  }
}
```

If the binary is not on `PATH`, set `command` to an absolute path such as
`/usr/local/bin/falcon-mcp` or `target/release/falcon-mcp`.

## Or install the plugin

The Falcon plugin adds the same MCP server plus Falcon's [agent skills](../skills.md), so Claude Code knows how to use the tools well (build loop, review triage, app verification, performance):

```
/plugin install falcon --marketplace viveky259259/falcon
```

`falcon-mcp` must still be on `PATH`. Use either the plugin or the `.mcp.json` entry, not both, or the server is configured twice.

## Verify

Restart Claude Code in the repo. The Falcon MCP server should expose exactly
these tools:

- `lint_file`
- `lint_diff`
- `review`
- `explain`
- `fix_safe`
- `doctor`
- `score`
- `conventions`
- `generate_tests`
- `run_app`
- `stop_app`
- `reload`
- `screenshot`
- `widget_tree`
- `interact`
- `logs`
- `tree_diff`
- `app_metrics`
- `journey`
- `verify`

Falcon uses stdio transport only. It does not open a local port or require auth.

The tools from `run_app` to `verify` need Falcon 0.7.0 or later (`falcon --version`). They have been run on macOS desktop and the iOS simulator; see [the MCP reference](../mcp.md#where-they-have-been-run) for what is untested.
