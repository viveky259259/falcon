# Agent skills

Falcon ships five skills: instructions an agent loads when a task matches, so it uses Falcon the way it is meant to be used rather than only the obvious tools.

| Skill | Use it for |
|---|---|
| `falcon-setup` | Installing or checking Falcon, connecting it to an agent, driving `falcon-mcp` from a shell |
| `falcon-dev-loop` | Building or changing a feature: conventions, lint after each edit, review and score, run and drive the app, leave tests |
| `falcon-review` | Reviewing a diff, branch or PR: triage findings into bugs, risks, style and false positives, and report them ranked |
| `falcon-verify-app` | Running the app on a device, driving it by key, and keeping evidence (logs, screenshots, journeys, integration tests) |
| `falcon-performance` | Memory (with GC to tell leaks from garbage), rebuilds, frame timing, CPU, network, and benchmark protocol |

The source is [`plugin/skills/`](../plugin/skills). The same files are built into the `falcon` binary.

## Claude Code plugin

The repository is a Claude Code plugin marketplace. The plugin bundles the skills and the `falcon-mcp` server, which must be on `PATH` (see [install](install/claude-code.md)):

```
/plugin install falcon --marketplace viveky259259/falcon
```

On Claude Code before 2.1.275, add the marketplace first: `/plugin marketplace add viveky259259/falcon`, then `/plugin install falcon@falcon`. From a shell: `claude plugin marketplace add viveky259259/falcon` and `claude plugin install falcon@falcon` (add `--scope project` to record it in the project's settings).

Plugin skills appear as `falcon:falcon-review` and so on.

## Into a project, for any agent

```bash
falcon x agents skills list
falcon x agents skills install .                  # .claude/skills and .agents/skills
falcon x agents skills install . --agent claude   # or codex
```

Files that already match are left alone. A skill file that differs, from an older Falcon or edited by you, is kept unless you pass `--force`. Commit the folders if the whole team should get the skills.

## Frontmatter must be valid YAML

A skill whose frontmatter doesn't parse is still listed by name, but without its description, and an agent rarely chooses it. An unquoted description containing `: ` is the usual cause, so Falcon's descriptions are quoted and a test parses each frontmatter as YAML. The Falcon MCP server's instructions also name the skill for each kind of task, so an agent connected to `falcon-mcp` finds them by name either way.

## Changing a skill

Edit `plugin/skills/<name>/SKILL.md`. A new skill needs its folder and a line in `SKILLS` in `src/agents/skills.rs`; a test fails if the two disagree, if the frontmatter isn't valid YAML or its `name` doesn't match the folder, or if a Falcon MCP tool's name appears as a word in no skill. Bump `version` in `plugin/.claude-plugin/plugin.json` with the crate version (a test checks they match): installed plugins only update when it changes. Check the manifests with:

```bash
claude plugin validate .
claude plugin validate ./plugin --strict
```
