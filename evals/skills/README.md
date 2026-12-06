# Skill evals

How Falcon's agent skills (`plugin/skills/`) are tested and tuned. A skill earns its place only if it (1) is correct, (2) triggers when it should and stays quiet when it shouldn't, and (3) makes an agent behave measurably better than the same agent with the same tools and no skill.

## Strategy

Three layers, cheapest first. A change to a skill has to pass all three.

| Layer | Question | How | Cost |
|---|---|---|---|
| 0. Static | Does the skill teach calls the server accepts? Is it cheap to carry? | Rust tests in `src/agents/skills.rs`: every `tool {param: value}` and `"action"` in a skill matches the live tool schemas (names and enum values); every MCP tool is covered; names, descriptions and plugin version are consistent. Token cost per skill measured. | Free, runs in CI |
| 1. Routing | Given a user prompt, does the right skill fire, and no skill for unrelated prompts? | `claude plugin eval --ablation none` over `routing/`: one case per prompt in [`routing.json`](routing.json), graded by whether the `Skill` tool was called with the expected skill. 25 positive prompts (5 per skill) and 6 negatives, including near-misses (a Flutter concept question, a `pubspec.yaml` edit). | Seconds per case |
| 2. Behaviour | Does the skill change what the agent does, for the better? | `run_behaviour.py`: real tasks in a copy of the calculator app, run twice: **with** the plugin (skills + `falcon-mcp`) and **without** skills but with the same `falcon-mcp` server. The transcript's tool calls and final answer are checked against the habits the skill teaches. | Minutes per run |

`claude plugin eval`'s own baseline removes the whole plugin, MCP server included, so the comparison would measure whether the tools exist rather than what the skill adds. That is why layer 2 uses its own harness and keeps the server in both arms.

### Metrics

- Routing: per-skill recall (prompts for that skill that fired it), precision (fires of that skill that were right), and false-trigger rate on the negatives.
- Behaviour: per task, the fraction of the skill's checks the run met, with and without skills; the difference is the skill's lift. Cost and turns per run, so a skill that helps by doing three times the work is visible.

### Optimizing

1. Fix anything layer 0 flags (wrong parameter, missing tool) before running models.
2. Routing failures change the **description** only: it is what the model sees when choosing. Missed triggers get the user's own words added ("janky", "PR"); false triggers get a narrower "Use when".
3. Behaviour failures change the **body**: a habit the agent skipped moves up, becomes an explicit step, or gets the reason it matters. A habit the agent already has without the skill is cut, to save tokens.
4. Re-run the failing layer, then the others, and keep the before/after numbers in [`RESULTS.md`](RESULTS.md).

## Run

```bash
cargo test agents::skills                       # layer 0
python3 evals/skills/test_run_behaviour.py      # the harness's scoring guards

# layer 1: a throwaway copy of plugin/ with the routing cases in it
python3 evals/skills/make_routing_suite.py --out /tmp/falcon-eval-plugin --runs 2 --model claude-sonnet-5-5
claude plugin eval /tmp/falcon-eval-plugin --eval-dir evals/routing --ablation none \
    --scaffold --no-publish --trust-plugin -j 4 --json /tmp/routing.json
python3 evals/skills/summarize.py routing /tmp/routing.json

# layer 2: needs Flutter, macOS, and a calculator app with macos/ to copy
cargo build --release --bin falcon-mcp
python3 evals/skills/run_behaviour.py --app /path/to/calc --mcp target/release/falcon-mcp \
    --model claude-sonnet-5-5 --out /tmp/behaviour.json
python3 evals/skills/summarize.py behaviour /tmp/behaviour.json
```
