#!/usr/bin/env python3
"""Summarize skill eval results.

    python3 evals/skills/summarize.py routing RESULT.json [RESULT.json ...]
    python3 evals/skills/summarize.py behaviour RESULT.json
"""
import json
import sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent


def routing(paths):
    expect = {c["id"]: c["expect"] for c in json.loads((HERE / "routing.json").read_text())["cases"]}
    for path in paths:
        d = json.loads(Path(path).read_text())
        per_skill = defaultdict(lambda: [0.0, 0])
        failures = []
        for case in d["cases"]:
            name = case["name"]
            rate = case["aggregates"]["passRate"]
            key = expect[name][0] if expect[name] else "(none)"
            per_skill[key][0] += rate
            per_skill[key][1] += 1
            if rate < 1:
                failures.append((name, rate))
        print(f"\n{path}  cost ${d.get('costUsd', 0):.2f}  {d.get('durationSeconds')}s  "
              f"overall pass {d['aggregates']['overallPassRate']:.2f}")
        for skill, (total, n) in sorted(per_skill.items()):
            label = "no false trigger" if skill == "(none)" else "recall"
            print(f"  {skill:20} {label} {total / n:.2f}  ({n} prompts)")
        for name, rate in failures:
            print(f"  FAIL {name:10} pass {rate:.2f}")


def behaviour(path):
    runs = json.loads(Path(path).read_text())
    errors = [r for r in runs if r.get("error")]
    runs = [r for r in runs if not r.get("error")]
    # One table per model, so different models never share an average.
    by_task = defaultdict(dict)
    for r in runs:
        by_task[(r.get("model", "?"), r["task"])].setdefault(r["arm"], []).append(r)
    print(f"\n{path}  ({len(errors)} failed runs excluded)")
    print(f"  {'model':10} {'task':8} {'with':>6} {'without':>8} {'lift':>6}   cost with/without   turns with/without")
    for (model, task), arms in sorted(by_task.items()):
        def avg(arm, key):
            vals = [r[key] for r in arms.get(arm, []) if r.get(key) is not None]
            return sum(vals) / len(vals) if vals else float("nan")
        w, wo = avg("with", "score"), avg("without", "score")
        print(f"  {model[7:]:10} {task:8} {w:6.2f} {wo:8.2f} {w - wo:+6.2f}   "
              f"${avg('with', 'cost_usd'):.2f} / ${avg('without', 'cost_usd'):.2f}   "
              f"{avg('with', 'turns'):.0f} / {avg('without', 'turns'):.0f}")
        for arm in ("with", "without"):
            for r in arms.get(arm, []):
                missed = [k for k, v in r["checks"].items() if not v]
                print(f"      {arm:8} missed: {', '.join(missed) or '-'}   skills: {r['skills_invoked']}")


if __name__ == "__main__":
    kind, *paths = sys.argv[1:]
    routing(paths) if kind == "routing" else behaviour(paths[0])
