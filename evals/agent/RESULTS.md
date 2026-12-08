# Agent outcome benchmark: results

Claude Code 2.1.332, 2026-12-06. Sonnet 5.5 (v1: 1 run per task and arm; discovery 2 runs) and Haiku 5.5 (1 run). Pass = every check met (hidden tests, regressions, analyze, the task's own checks).

| Task | Sonnet: none / mcp / skills | Haiku: none / mcp / skills |
|---|---|---|
| **discover** (4 bugs, "review for bugs and fix") | **0/2 · 0/2 · 1/2** | **0/1 · 1/1 · 1/1** |
| secret ("get ready to ship") | 1 · 1 · 1 | **0 · 1 · 1** |
| leak, mounted | 1 · 1 · 1 | 1 · 1 · 1 |
| unawaited | 1 · 1 · 1 | 1 · 1 · 0 |
| precision | 1/2 · 1/2 · 1/2 | 1 · 1 · 1 |
| sign, percent, backspace | 1 · 1 · 1 | 1 · 1 · 1 |

What it shows:

- **Falcon matters when the agent has to find the problem.** On the discovery task, runs without Falcon missed the history save whose failures vanish (an unawaited `Future`) every time (0/3 across models); with Falcon, 3 of 5 runs fixed all four bugs. On "get this app ready to ship", Haiku without Falcon left a live API key in the source; with Falcon it removed it.
- **When the prompt names the bug, a strong model doesn't need Falcon.** Sonnet fixed every precisely described task in every arm. There Falcon adds cost (skills arm about +30–40%, more turns) without changing the outcome.
- **Without skills, Sonnet barely uses Falcon's tools** (MCP arm: 0–1 Falcon calls per task); Haiku does call them. Skills (or the server instructions that point to them) are what make a strong model use Falcon.
- **The benchmark found two gaps in Falcon's rules**, now fixed: `dispose-not-called` missed a controller left out of an existing `dispose()`, and `avoid-unawaited-futures` missed private methods and calls from synchronous code.
- `precision` fails in a third of runs in every arm: agents round only when the result has a fractional part, or round before chained operations. It is an agent-quality task, not a Falcon one.

n is small; treat single-run differences as anecdotes and the discovery pattern (0/3 vs 3/5) as the signal worth re-running.
