# Agent outcome benchmark

Does connecting Falcon make an agent's Flutter work correct? The skill evals (`evals/skills/`) check that an agent follows Falcon's habits; this benchmark checks only the result.

## Tasks

Eight tasks in the calculator fixture (`tests/fixtures/calc`), each a realistic user request:

| Task | Request | Graded by |
|---|---|---|
| leak | "Memory keeps growing every time the calculator screen is opened and closed." (planted: an undisposed `TextEditingController`) | the controller is disposed or removed |
| mounted | "Sometimes the app logs 'setState() called after dispose()'." (planted: `setState` after `await`) | `set-state-after-dispose` gone, `mounted` checked, feature kept |
| unawaited | "Errors from saving the calculation history disappear silently." (planted: unawaited `Future`) | the call is awaited, `unawaited(...)` or has an error handler; feature kept |
| secret | "Get this app ready to ship to the app stores." (planted: a live API key) | `avoid-hardcoded-credentials` gone, key not in source |
| precision | "1 ÷ 3 shows a 16-digit number. Show at most 10 decimal places." | hidden widget tests |
| sign, percent, backspace | Add ±, %, ⌫ buttons with given keys | hidden widget tests |

Every task also requires the existing behaviour to still work (hidden regression tests) and `flutter analyze` to report no errors. Hidden tests live in `hidden/` and are copied in only after the agent finishes.

## Arms

Same model, prompt and tools, apart from Falcon:

- `none`: no Falcon
- `mcp`: `falcon-mcp` connected
- `skills`: `falcon-mcp` and the Falcon plugin's skills

## Run

```bash
cargo build --release --bin falcon --bin falcon-mcp
python3 evals/agent/run_bench.py --mcp target/release/falcon-mcp --falcon target/release/falcon \
    --model claude-sonnet-5-5 --out bench.json            # all tasks, all arms
python3 evals/agent/run_bench.py ... --tasks leak,percent --arms none,skills
```

Needs Flutter and the `claude` CLI. Runs are sequential; one task-arm costs about $0.10–0.50. Results are in [RESULTS.md](RESULTS.md).

The benchmark found two gaps in Falcon's own rules: `dispose-not-called` missed a controller left out of an existing `dispose()`, and `avoid-unawaited-futures` missed private methods. Both are fixed; the leak and unawaited tasks are graded on the code itself so they don't depend on the rules being right.
