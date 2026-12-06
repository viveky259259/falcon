---
name: falcon-review
description: Review Flutter/Dart changes (a diff, branch or pull request) with Falcon and report findings that are real, ranked, and explained. Use when asked to review Flutter code, check a PR or branch, or audit code an agent wrote, in a project with the Falcon MCP tools or CLI.
---

# Review Flutter changes with Falcon

Falcon finds candidates; the review decides which are real. A review that forwards every finding teaches people to ignore Falcon.

## Gather

- Changed files only: `lint_diff {path, base_ref}` [`falcon review <path> --diff origin/main --format json`]. Default base is `origin/main`; use the PR's base branch.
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

## Check behaviour, not just text

When the change touches UI or state and the app can run, confirm the claimed behaviour with `falcon-verify-app`: run the flow with `interact` `steps` and read `changed`; check `logs {errors_only: true}`. A review that says "works" quotes that evidence.

## Report

Rank by severity. For each finding give: file:line, the rule (or "manual"), one sentence on what goes wrong and when, and the fix. Then:

- what was dropped as false positive (rule + reason)
- style findings as counts per rule
- the score delta, if measured
- what was not checked (no device, no tests run)

Posting to a PR (comments, approvals) needs the user's go-ahead.
