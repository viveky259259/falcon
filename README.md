# Falcon

**Rust-powered static analysis for Flutter/Dart — designed for AI-generated code.**

![Falcon AI Score](https://img.shields.io/badge/Falcon_AI_Score-72/100-yellow)
![License](https://img.shields.io/badge/license-MIT-blue)
![Rules](https://img.shields.io/badge/rules-61%2B-brightgreen)
![Tests](https://img.shields.io/badge/tests-3201-brightgreen)

Falcon is the only Flutter linter specifically designed to catch the bugs AI tools leave behind — missing dispose() calls, empty catch blocks, unawaited futures, hardcoded credentials, and 60 other rules. It checks a 2,000-file app in about 6 seconds on an 18-core Mac, scores your code 0-100, and integrates with AI tools via MCP for real-time self-correction.

## Why Falcon?

AI coding tools write Flutter code fast — but they also leave behind a
predictable set of bugs: controllers that are never disposed, empty `catch`
blocks that swallow errors, futures nobody awaits, and credentials hardcoded
in source. `dart analyze` catches type errors; it was not built to catch
these behavioral and security mistakes.

Falcon fills that gap:

- **Catches AI-generated bugs** — 61+ rules for Flutter, BLoC, Riverpod and
  accessibility, tuned for the mistakes AI tools actually make.
- **Scores your code 0–100** — one AI Code Quality Score with a
  6-dimension breakdown, so "is this AI-written code safe to ship?" has a
  concrete answer.
- **Fast enough for every save** — Rust + tree-sitter parsing checks a
  ~2,000-file app in about 6 seconds.
- **Works with your AI tool** — an MCP server lets Cursor, Windsurf and
  other MCP-compatible tools lint (and, from 0.7.0, run and drive) the app
  while generating code, so mistakes get fixed before you see them.
- **Free and MIT-licensed** — CLI, MCP/LSP servers, HTTP API and GitHub
  Action included. No paid tiers.

**Who is it for?** Flutter teams using AI coding assistants, reviewers who
want GitHub-ready PR comments on changed Dart files, and CI pipelines that
need a quality gate before AI-generated code reaches `main`.

## Table of Contents

- [Quick Start](#quick-start)
- [Semantic Analysis](#semantic-analysis)
- [AI Code Quality Score](#ai-code-quality-score)
- [Features](#features)
- [AI Tool Integration (MCP)](#ai-tool-integration-mcp)
- [CI/CD Integration](#cicd-integration)
- [Pricing](#pricing)
- [Performance](#performance)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [License](#license)

## Quick Start

```bash
# Install (macOS/Linux, no Rust toolchain needed)
curl -fsSL https://raw.githubusercontent.com/viveky259259/falcon/master/scripts/install.sh | sh

# Windows, macOS or Linux with Node.js 18+ — no Rust toolchain needed
npm install -g falcon-flutter

# Or with Rust installed — cargo binstall fetches a prebuilt binary,
# cargo install builds from source
cargo binstall falcon-flutter
cargo install falcon-flutter

# Score your project
falcon score .

# Review changed Dart files for a PR
falcon review . --base-ref origin/main --format gh

# Full analysis
falcon check .
```

Verify the install worked:

```bash
falcon --version   # 0.7.0 or later for the MCP running-app tools
falcon doctor      # diagnose your Flutter/Dart toolchain
```

See [Installation](docs/getting-started.md#installation) for Windows, platform notes and other package managers.

## Semantic Analysis

`falcon review` runs semantic analysis automatically when a Dart project has
`.dart_tool/package_config.json`. Semantic mode shells out to
`dart analyze --format=json`, then lets analyzer diagnostics win on the same
file, line, and rule class. Falcon still reports behavioral and security
findings that the analyzer does not own. Use `--semantic` to opt in explicitly
or `--no-defer-to-analyzer` (`--no-defer`) when you need to audit the raw
Falcon output.

`falcon check` stays syntactic by default, including in editor-save and
pre-commit flows. Use `falcon check --semantic` in CI when the Dart analyzer
shellout is acceptable.

## AI Code Quality Score

```
$ falcon score .

  AI Code Quality Score: 72/100 (Grade: C)

    Resource Safety      85/100 ████████████████░░░░
    Error Handling       45/100 █████████░░░░░░░░░░░ · 8 empty catches
    Type Safety          90/100 ██████████████████░░
    Security            100/100 ████████████████████
    Convention Match     68/100 █████████████░░░░░░░
    Complexity           55/100 ███████████░░░░░░░░░
```

## Features

| Feature | Command | Description |
|---|---|---|
| **App Manager** | `falcon x manage health` | Unified 0-100 health score across 6 dimensions |
| **Dep Manager** | `falcon x manage deps` | Unused deps, version issues, path/git deps |
| **Architect** | `falcon x manage arch` | Architecture governance, layer violations, hotspots |
| **Maintenance** | `falcon x manage maint` | Tech debt score, cleanup tasks, auto-fix pipeline |
| **AI Score** | `falcon score` | 0-100 AI Code Quality Score with 6-dimension breakdown |
| **61+ Rules** | `falcon check` | Flutter, BLoC, Riverpod, accessibility rules |
| **MCP Server** | `falcon-mcp` | AI tools lint their code and, from 0.7.0, run, hot reload, see and drive the app |
| **PR Comments** | `falcon review --format gh` | Generate GitHub-ready PR review markdown |
| **Vulnerability** | `falcon x vuln-scan` | Security radar with CWE classification |
| **Risk Prediction** | `falcon x predict` | Predict production issues from patterns |
| **Test Generation** | `falcon x test-gen` | Generate test stubs from code analysis |
| **Refactoring Sim** | `falcon x refactor-sim` | "What if we migrate to Riverpod?" impact |
| **Policies** | `falcon x enterprise` | Local policy checks, audit log, compliance report |
| **HTTP API** | `falcon x api` | REST API for integrations |

[See all 90+ commands →](docs/cli-reference.md)

### `falcon doctor` — fix your toolchain

```
falcon doctor                      # diagnose, then offer to fix what's broken
falcon doctor --fix --yes          # unattended: install everything with recommended defaults
falcon doctor --dry-run            # show the plan without touching anything
falcon doctor --only flutter --channel stable --flutter-version 3.24.5
falcon doctor --offline               # diagnose only — never fetch the release manifest
```

`--fix --yes` installs unattended, but one step never happens for you: Falcon
does not edit your shell rc file. It prints the `export PATH=` line and names
the rc file your shell reads — `flutter` stays off PATH in your current shell
until you run that line yourself (or open a new one).

Falcon checks Flutter, Dart, CocoaPods, the Android SDK and Xcode — but only
the ones your project actually needs. A project with no `ios/` directory is
never asked about Xcode.

When the Flutter SDK is missing, Falcon reads Google's release manifest,
offers the version your project pins (`.fvmrc`, `.tool-versions`, your CI
workflow, or the constraints in `pubspec.yaml`) alongside the latest on your
chosen channel, downloads it, verifies its checksum, and extracts it. Pass
`--dir` to choose where it goes — the SDK archive contains a top-level
`flutter/` directory, so the path you name must itself end in `flutter`
(`~/sdks/flutter`, not `~/sdks/myflutter`). A mismatched `--dir` is rejected
at plan-build time, before anything is downloaded.

Even without `--fix`, plain `falcon doctor` fetches Google's release manifest
so it can name a concrete version to offer. On a locked-down network that
fetch can stall for many seconds before giving up. Pass `--offline` to skip
it entirely — every check still runs and reports real information, but any
offered fix degrades to a manual instruction instead of an automatic install.

Two things Falcon will never do: run `sudo`, or accept a licence agreement for
you. Those steps are printed for you to run — Falcon does not re-check
afterwards; re-run `falcon doctor` yourself once you've done them.

Exit codes: `0` healthy, `1` warnings, `2` a check or fix failed, or the
command was used incorrectly, `3` manual action required. `--format json`
is diagnosis-only — it never prompts and never installs, even with `--fix`
— and reports `fixes_applied: false` with a reason instead. Agents that
need to drive an install use the MCP `doctor` tool instead.

## AI Tool Integration (MCP)

Add Falcon to Cursor, Windsurf, or any MCP-compatible AI tool:

```json
{
  "mcpServers": {
    "falcon": { "command": "falcon-mcp" }
  }
}
```

Falcon analyzes Flutter code in real-time during generation — the AI self-corrects before showing you buggy code.

From 0.7.0 the agent can also run the app and check its own work: `run_app`, edit, `reload`, read `logs` for exceptions, look at the screen with `widget_tree` and `screenshot`, use it with `interact` (tap, type, scroll, back), and run an integration test with `verify`. See [docs/mcp.md](docs/mcp.md).

**Check your version first.** `falcon --version` must say 0.7.0 or later for the running-app tools. Falcon 0.6.0 has the code tools only (`lint_file`, `lint_diff`, `review`, `explain`, `fix_safe`, `doctor`).

What the running-app tools have been run on:

| Target | Status |
|---|---|
| macOS desktop, debug build | Run end to end: [docs/loop-evidence](docs/loop-evidence/README.md) |
| iOS simulator, debug build | Run end to end: [docs/loop-evidence](docs/loop-evidence/README.md) |
| Android emulator or device | Not tested |
| Physical iPhone or iPad | Not tested |
| Windows and Linux desktop | Not tested |
| Flutter web | `screenshot` is not supported; the other tools are not tested |
| Profile and release builds | `widget_tree` and `interact` do not work; they need a debug build |

Every MCP call is recorded under `.falcon-data/sessions/`. `falcon x session report .` turns the newest session into a page: each step Falcon took, with its arguments, results, timing and screenshots. The same view runs inside Flutter DevTools as a **Falcon** tab, live while the agent works, when the app has `falcon_cli` as a dev dependency. See [docs/mcp.md](docs/mcp.md#session-recording-and-report).

Falcon runs the app, sends taps and text, returns the logs, reloads and runs tests. It does not write the fix: the agent does, with its own editing tools. The evidence page lists what one recorded run does and does not show.

### Agent skills

Falcon ships skills that teach an agent how to use it well: `falcon-setup`, `falcon-dev-loop` (build a feature with Falcon checking each step), `falcon-review` (triage findings into bugs, risks, style and false positives), `falcon-verify-app` (drive the app by key and keep evidence) and `falcon-performance` (memory with GC, rebuilds, jank, benchmarks).

In Claude Code, install them with the MCP server as a plugin (the `falcon` binaries must be installed):

```
/plugin install falcon --marketplace viveky259259/falcon
```

For any project and other agents, write them into the repo: `falcon x agents skills install .` creates `.claude/skills/` (Claude Code) and `.agents/skills/` (Codex and other agents that read it). See [docs/skills.md](docs/skills.md).

## CI/CD Integration

### GitHub Actions

```yaml
- name: Install Falcon
  run: cargo install falcon-flutter
- name: Analyze
  run: falcon check . --fail-on error
- name: PR Comment
  run: falcon review . --base-ref origin/main --format gh | gh pr comment --body-file -
```

### Presets

```bash
falcon check --preset ai-generated    # 26 rules for AI code
falcon check --preset strict          # All rules, max severity
falcon check --preset flutter         # Flutter best practices
```

## Pricing

Everything in this repository is free and MIT-licensed: the CLI, the MCP and
LSP servers, the HTTP API, the GitHub Action, and the local policy, audit-log
and compliance commands. Falcon has no paid tiers today.

Hosted team features, such as a shared dashboard, single sign-on (SSO) and a
centralized audit log, do not exist yet. If your organization needs them,
[open an issue](https://github.com/viveky259259/falcon/issues) describing the
requirement.

## Performance

Falcon is written in Rust with rayon parallelism and tree-sitter parsing. Times on
open-source Flutter apps, measured with a release build on an Apple M5 Max (18
cores), median of 3 runs:

| Project | Dart files | Lines | `falcon check` | `falcon score` | Peak memory (`check`) |
|---|---:|---:|---:|---:|---:|
| [provider_shopper](https://github.com/flutter/samples/tree/main/provider_shopper) | 11 | 691 | 0.05 s | 0.02 s | 17 MB |
| [flutter_todos](https://github.com/felangel/bloc/tree/master/examples/flutter_todos) | 75 | 5,178 | 0.14 s | 0.11 s | 25 MB |
| [LocalSend](https://github.com/localsend/localsend) | 250 | 29,874 | 0.76 s | 0.69 s | 60 MB |
| [AppFlowy](https://github.com/AppFlowy-IO/AppFlowy) | 1,974 | 305,635 | 6.4 s | 6.0 s | 303 MB |

`falcon check` includes saving the project graph (`.falcon-data/project-graph.json`);
`falcon graph` alone takes 0.5 s on AppFlowy. Expect slower times on machines with
fewer cores.

## Documentation

- [Getting Started](docs/getting-started.md)
- [CLI Reference](docs/cli-reference.md) (all 90+ commands)
- [Native integration verification](docs/native-verification.md) and [project verification skill](.agents/skills/verify/SKILL.md)
- [Rule Catalog](docs/rule-catalog.md) (61+ rules)
- [State of AI-Generated Flutter Code 2026](content/state-of-ai-flutter-code-2026.md)

## Contributing

Contributions welcome! Falcon is MIT-licensed; see [LICENSE](LICENSE).
To report a security issue, follow [SECURITY.md](SECURITY.md) rather than opening a public issue.

```bash
git clone https://github.com/viveky259259/falcon
cd falcon
cargo test    # run the full test suite
cargo build   # Fast build
```

## License

MIT — free for everyone, forever.

---

Built by [Vivek Yadav](https://github.com/viveky259259)
