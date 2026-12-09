---
name: falcon-review
description: "Use to review Flutter/Dart code changes, before reading the diff or running git: 'review my changes', a branch, a diff, a pull request or PR number, 'is this safe to ship or merge', 'check this branch for bugs', or auditing code an AI wrote. Runs Falcon on the changed code and triages its findings into bugs, risks, style and false positives, ranked, with file:line."
---

# Review Flutter changes with Falcon

Falcon finds candidates; the review decides which are real. A review that forwards every finding teaches people to ignore Falcon.

## Gather

- Changed files only, triaged: `lint_diff {path, base_ref, triage: true}` [`falcon review <path> --diff origin/main --format review`]. It returns a verdict, `must_fix` (bugs: security, lifecycle, lost errors), `should_fix` (risks), style counts, `manual_checks`, and `markdown` ready to post. Default base is `origin/main`; use the PR's base branch.
- Whole project, for context: `review {path, preset: "ai-generated"}` for agent-written code, otherwise the project's own config.
- `score {path}` before and after when the change is large; report the delta and the dimension that moved.
- `falcon review --semantic` also runs `dart analyze` and defers Falcon findings on the same line, which removes duplicates with the analyzer.

## Triage every finding

For each finding, read the code at the line before deciding. Classify it:

1. **Bug**: wrong behaviour, a crash, a leak (undisposed controller, subscription, `setState` after dispose), a security problem (hardcoded credential, insecure transport). Report it first.
2. **Risk**: likely to break later (missing `mounted` check after `await`, unawaited future in build, nested conditionals in critical paths). Report it.
3. **Style**: naming, magic numbers, trailing commas, ordering. Mention as a count, not one by one, unless the project's conventions require them.
4. **False positive**: the rule misread the code. Run `explain {rule}`; if its explanation excludes this case, drop it and note the rule, so it can be reported upstream.

Only findings in changed lines belong in a PR review. Pre-existing problems go in a separate, short list.

Then read every changed `State` class yourself for the lifecycle bugs static rules can miss:

- a controller, stream subscription, timer or notifier created but not disposed in `dispose()`
- `setState` (or `context` use) after an `await` without an `if (!mounted) return;` first
- a `Future` started without `await` or `unawaited(...)`, especially in `initState` or `build`, whose errors would vanish

## Check behaviour, not just text

When the change touches UI or state and the app can run, confirm the claimed behaviour with `falcon-verify-app`: run the flow with `interact` `steps` and read `changed`; check `logs {errors_only: true}`. A review that says "works" quotes that evidence.

## Report

Rank by severity. For each finding give: file:line, the rule (or "manual"), one sentence on what goes wrong and when, and the fix. Then:

- what was dropped as false positive (rule + reason)
- style findings as counts per rule
- the score delta, if measured
- what was not checked (no device, no tests run)

Posting to a PR (comments, approvals) needs the user's go-ahead.
