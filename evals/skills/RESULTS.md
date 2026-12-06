# Skill eval results

Sonnet 5.5 and Haiku 5.5, Claude Code 2.1.332, 2026-12-06. Calculator app on macOS.

## Layer 0: static

All skills pass `skill_tool_calls_match_the_tool_schemas` (parameters, enum values, interact actions), and now so do the server instructions; extending the check to them found `lint_file {path:<file>}` in the instructions, where the parameter is `file_path`. Planted errors (`lint_file {path}`, `kind: "widget"`) are caught. Cost: about 360 tokens of descriptions per session, 650–950 tokens per skill body when loaded.

## Layer 1: routing (31 prompts × 2 runs, `claude plugin eval`, clean sandbox)

| Skill recall | Sonnet v1 | Sonnet v3 | Haiku v1 | Haiku v3 |
|---|---|---|---|---|
| falcon-dev-loop | 0.00 | **1.00** | 0.00 | **0.90** |
| falcon-performance | 0.40 | 0.90 | 0.40 | 0.80 |
| falcon-review | 0.90 | **1.00** | 0.20 | **0.90** |
| falcon-setup | 0.80 | 1.00 | 0.90 | 1.00 |
| falcon-verify-app | 0.90 | 1.00 | 0.60 | 0.80 |
| no false trigger (6 negatives) | 1.00 | 1.00 | 1.00 | 1.00 |
| **overall pass** | 0.68 | **0.98** | 0.53 | **0.90** |

v1 descriptions said what each skill does with Falcon ("Build or change a Flutter feature with Falcon…"); traces showed the model never considered them and went straight to Read/Edit. v2 descriptions start with the user's words and the moment ("Use before writing or editing Dart code…", "…instead of guessing from the code"). v3 adds "before reading the diff or running git" to review, and a realistic fixture (main + feature branch + uncommitted change) so "review this branch against main" makes sense.

Remaining misses: Haiku occasionally explores first on "screenshot of the main screen" and on network/rebuild questions.

## Layer 2: behaviour (with skills vs without, same falcon-mcp, real Claude Code environment)

The real environment has about 190 skills installed. There Claude Code lists most skills **without their descriptions**, so description tuning alone didn't make review or dev-loop load. The fix was in the MCP server instructions, which are always visible: a direct task → skill mapping, and "before your first edit to any .dart file, load falcon-dev-loop".

| Task (checks) | v1 with | final with | without (final server) | lift |
|---|---|---|---|---|
| setup (4) | 1.00 | 1.00 | 0.75 | +0.25 |
| review (5: Falcon on the diff, 3 planted bugs found, file:line) | 0.60 | 0.90 | 0.40 | **+0.50** |
| dev-loop (7) | 0.43 | **0.86** | 0.43 | **+0.43** |
| verify-app (6) | 0.83 | 1.00 | 1.00 | 0 |
| performance (5) | 1.00 | 1.00 | 1.00 | 0 |

- dev-loop, once loaded, still skipped conventions, review/score and tests "for a small change". A "Done means, for every change, however small" list with the cost of each step took it from 0.43 to 0.86. The remaining miss is the test step (one run skipped it and said so, one edited a widget test).
- review gained a manual lifecycle pass (dispose, `mounted` after `await`, unawaited futures) after a run missed the unawaited future in `initState`.
- verify-app and performance: the improved server instructions bring the no-skill arm to the same score; the skills' remaining value there is consistency (performance: 12 vs 18–24 turns in v1/v2).
- Runs cost $0.10–0.30 each.

n is small (2 runs with, 1–2 without per task); treat differences under 0.2 as noise.
