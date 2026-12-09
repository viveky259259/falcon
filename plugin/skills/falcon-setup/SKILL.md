---
name: falcon-setup
description: "Install, update, check or connect Falcon (falcon, falcon-mcp, falcon-lsp) for a Flutter project. Use when Falcon or its MCP tools are missing, broken, outdated or not showing up, when asked which Falcon version is installed or whether it is current, or to call falcon-mcp from a shell or script without an MCP client."
---

# Set up Falcon

Falcon ships three binaries: `falcon` (CLI), `falcon-mcp` (MCP server, stdio) and `falcon-lsp` (editor diagnostics).

## Check what is installed

```bash
falcon --version
which falcon falcon-mcp falcon-lsp
```

The version number alone does not tell a release from a newer build of `master`: both report the same version. When it matters, start `falcon-mcp` and read its instructions (below); newer servers describe `interact` `steps` and `app_metrics` `gc`.

## Install

- Latest fixes, needs a Rust toolchain: `cargo install --git https://github.com/viveky259259/falcon --locked falcon-flutter`
- Latest release, no Rust needed: `curl -fsSL https://raw.githubusercontent.com/viveky259259/falcon/master/scripts/install.sh | sh` (installs to `~/.local/bin`; `--version vX.Y.Z` pins one)

Never change the user's Flutter or Rust toolchain to make an install work; report what is missing.

## Check the Flutter toolchain

The MCP `doctor` tool with just `path` lists every check and the questions a fix needs. Only call it again with `execute: true` when the user agrees to install something.

## Connect an agent

Claude Code, at the Flutter project root, `.mcp.json`:

```json
{ "mcpServers": { "falcon": { "command": "falcon-mcp", "args": [] } } }
```

Use an absolute path for `command` if `falcon-mcp` is not on `PATH`. Restart the agent; the server lists 20 tools (`lint_file` … `verify`). The server's `initialize` result carries `instructions`: the intended workflow. Read them once per session.

Other agents: `falcon x agents init <path>` writes `AGENTS.md` files, and `falcon x agents skills install <path>` writes these skills for Claude Code (`.claude/skills`) and Codex-style agents (`.agents/skills`).

## Without an MCP client

The running-app tools keep state inside one `falcon-mcp` process, so every call must reach the same server. From a Falcon checkout, `scripts/mcp_session.py` keeps one alive across shell commands:

```bash
scripts/mcp_session.py start --bin "$(which falcon-mcp)"
scripts/mcp_session.py call run_app '{"path": "/abs/path/to/app", "device": "macos"}'
scripts/mcp_session.py call interact '{"action": "tap", "find": {"key": "submit"}}'
scripts/mcp_session.py call stop_app
scripts/mcp_session.py stop
```

`init.json` in the session directory holds the server instructions, `tools.json` the schemas, and `calls.log` every call with its timing. Pass absolute paths in tool arguments.

## Where Falcon keeps data

Falcon writes per-project data under `<project>/.falcon-data/` (project graph, recorded MCP sessions, history). It belongs to that project; add it to `.gitignore` unless the team wants it committed.
