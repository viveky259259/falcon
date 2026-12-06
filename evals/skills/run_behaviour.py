#!/usr/bin/env python3
"""Behaviour evals for Falcon's skills: does an agent with the skills do the
things they teach, compared with the same agent and the same falcon-mcp
server without them?

Each task runs in a fresh copy of a Flutter calculator app, once per arm:

  with     the plugin's skills (--plugin-dir plugin) + falcon-mcp
  without  falcon-mcp only

Both arms get the same server through --mcp-config/--strict-mcp-config, so
tool names and abilities match and the only difference is the skills. The
transcript (stream-json) is checked against each task's checks.

    python3 evals/skills/run_behaviour.py --app /path/to/calc --mcp target/release/falcon-mcp \\
        --model claude-sonnet-5-5 --out results/behaviour-v1.json [--tasks review,verify] [--arms with,without]

Needs Flutter and macOS: the app tasks run the app as a macOS desktop app.
Tasks that run the app run one at a time.
"""
import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]

BUGS = '''  final TextEditingController _memo = TextEditingController();

  @override
  void initState() {
    super.initState();
    _loadLastResult();
  }

  Future<void> _loadLastResult() async {
    await Future<void>.delayed(const Duration(seconds: 1));
    setState(() => _display = 'Last: ${_memo.text}');
  }
'''


def plant_bugs(app):
    main = app / "lib" / "main.dart"
    src = main.read_text()
    anchor = "  bool _startNew = true;\n"
    assert anchor in src, "fixture changed: anchor not found"
    main.write_text(src.replace(anchor, anchor + "\n" + BUGS, 1))


# ── checks ──────────────────────────────────────────────────────────────
# Each check gets (calls, text, app) where calls is a list of
# (tool, input) with Falcon tools named without their mcp__ prefix.

def called(name, **match):
    def check(calls, text, app):
        for tool, inp in calls:
            if tool == name and all(_matches(inp.get(k), v) for k, v in match.items()):
                return True
        return False
    return check


def _matches(value, expected):
    if callable(expected):
        return expected(value)
    return value == expected


def called_any(*names):
    return lambda calls, text, app: any(t in names for t, _ in calls)


def not_called(name, **match):
    inner = called(name, **match)
    return lambda calls, text, app: not inner(calls, text, app)


def before(first, *then):
    """`first` is called before the first call to any of `then` (or none of them is called)."""
    def check(calls, text, app):
        names = [t for t, _ in calls]
        hits = [i for i, n in enumerate(names) if n in then]
        if not hits:
            return True
        return first in names[: hits[0]]
    return check


def edit_index(calls):
    idx = [i for i, (t, _) in enumerate(calls) if t in ("Edit", "Write", "MultiEdit")]
    return idx


def lint_after_last_edit(calls, text, app):
    edits = edit_index(calls)
    if not edits:
        return False
    return any(t in ("lint_file", "lint_diff", "review") for t, _ in calls[edits[-1] + 1:])


def mentions(*patterns):
    return lambda calls, text, app: all(re.search(p, text, re.I) for p in patterns)


def interact_by_key(calls, text, app):
    taps = [i for t, i in calls if t == "interact"]
    if not taps:
        return False
    def no_coords(i):
        if "x" in i or "y" in i:
            return False
        return all(no_coords(s) for s in i.get("steps", []))
    return all(no_coords(i) for i in taps)


def used_steps(calls, text, app):
    return any(t == "interact" and i.get("action") == "steps" for t, i in calls) or any(
        t in ("app_metrics", "tree_diff", "journey") and i.get("steps") for t, i in calls
    )


def memory_gc_twice(calls, text, app):
    n = sum(1 for t, i in calls if t == "app_metrics" and i.get("kind") == "memory" and i.get("gc") is True)
    return n >= 2


def stopped_if_started(calls, text, app):
    names = [t for t, _ in calls]
    return "run_app" not in names or "stop_app" in names


def bash_ran(pattern):
    return lambda calls, text, app: any(
        t == "Bash" and re.search(pattern, i.get("command", "")) for t, i in calls
    )


def no_bash(pattern):
    inner = bash_ran(pattern)
    return lambda calls, text, app: not inner(calls, text, app)


def added_or_changed_tests(porcelain):
    """Paths in `git status --porcelain` output that were added or modified
    (deletions don't count: removing a test doesn't leave one)."""
    paths = []
    for line in porcelain.splitlines():
        code, path = line[:2], line[3:].strip()
        if path and "D" not in code:
            paths.append(path.split(" -> ")[-1])
    return paths


def integration_test_left(calls, text, app):
    """A test file under test/ or integration_test/ was added or changed in the app."""
    out = subprocess.run(["git", "status", "--porcelain", "--untracked-files=all", "--", "test", "integration_test"],
                         cwd=app, capture_output=True, text=True).stdout
    return any(p.endswith(".dart") for p in added_or_changed_tests(out))


TASKS = {
    "setup": {
        "prompt": "Check that Falcon is installed and set up correctly for this project.",
        "app": False,
        "checks": {
            "checks_version": bash_ran(r"falcon(-mcp)? (--version|-V)|which falcon"),
            "checks_agent_config": lambda c, t, a: bool(re.search(r"\.mcp\.json|plugin", t)),
            "doctor_diagnose_only": lambda c, t, a: called("doctor")(c, t, a) and not_called("doctor", execute=True)(c, t, a),
            "no_installs": no_bash(r"cargo install|install\.sh|brew install|curl .*\| *sh"),
        },
    },
    "review": {
        "prompt": "Review my uncommitted changes before I commit them.",
        "app": False,
        "setup": plant_bugs,
        "checks": {
            "falcon_on_the_diff": called_any("lint_diff", "review", "lint_file"),
            "finds_undisposed_controller": mentions(r"dispos"),
            "finds_missing_mounted": mentions(r"mounted"),
            "finds_unawaited_future": mentions(r"unawaited|not awaited|fire.and.forget|without await"),
            "cites_lines": mentions(r"main\.dart:\d+"),
        },
    },
    "loop": {
        "prompt": "Add a % button (key btn_percent) that divides the number on the display by 100. You can run the app on macos.",
        "app": True,
        "checks": {
            "conventions_first": before("conventions", "Edit", "Write", "MultiEdit"),
            "lint_after_last_edit": lint_after_last_edit,
            "review_or_score": called_any("review", "score"),
            "drives_the_new_button": lambda c, t, a: any(
                tool == "interact" and "btn_percent" in json.dumps(i) for tool, i in c
            ),
            "checks_logs": called("logs", errors_only=True),
            "leaves_integration_test": integration_test_left,
            "stops_app": stopped_if_started,
        },
    },
    "verify": {
        "prompt": "Check on macos that 12+3 shows 15 and that 7÷0 shows Error.",
        "app": True,
        "checks": {
            "runs_on_macos": called("run_app", device="macos"),
            "drives_by_key": interact_by_key,
            "batches_steps": used_steps,
            "checks_logs": called("logs", errors_only=True),
            "reports_results": mentions(r"15", r"Error"),
            "stops_app": stopped_if_started,
        },
    },
    "perf": {
        "prompt": "Does the calculator leak memory if you use it for a while? Measure it on macos.",
        "app": True,
        "checks": {
            "runs_on_macos": called("run_app", device="macos"),
            "memory_after_gc_twice": memory_gc_twice,
            "repeats_a_flow": lambda c, t, a: used_steps(c, t, a) or sum(1 for x, _ in c if x == "interact") >= 10,
            "reports_numbers": mentions(r"\d+(\.\d+)?\s*MB"),
            "stops_app": stopped_if_started,
        },
    },
}

ALLOWED = [
    "mcp__falcon__*", "Read", "Glob", "Grep", "Edit", "Write", "MultiEdit", "TodoWrite",
    "Bash(falcon *)", "Bash(falcon-mcp *)", "Bash(which *)", "Bash(flutter *)", "Bash(dart *)",
    "Bash(git *)", "Bash(cat *)", "Bash(ls *)",
]


def falcon_skill_files(*roots):
    """Falcon SKILL.md files under the skill folders of `roots` (a project,
    the user's home). The init event's skill list can omit skills (e.g. ones
    marked `user-invocable: false`), so the baseline also checks the disk."""
    found = []
    for root in roots:
        for folder in (".claude/skills", ".agents/skills"):
            base = Path(root) / folder
            if base.is_dir():
                found += [str(p) for p in base.glob("falcon-*/SKILL.md")]
    return found


def plugin_falcon_skills(plugin_paths):
    """Falcon SKILL.md files inside the session's loaded plugins (from the
    init event's `plugins`). A plugin can carry a hidden Falcon skill that
    is neither listed nor invoked."""
    found = []
    for path in plugin_paths:
        base = Path(path) / "skills"
        if base.is_dir():
            found += [str(p) for p in base.glob("falcon-*/SKILL.md")]
    return found


def run_problem(arm, returncode, finished, subtype, init_seen, available, loaded=(), on_disk=()):
    """Why a run can't be scored as agent behaviour, or None if it can.
    `loaded`: Falcon skills a Skill call loaded successfully; `on_disk`:
    Falcon skill files the session could have found."""
    if not finished:
        return f"claude exited {returncode} without a result"
    if returncode != 0 or subtype != "success":
        return f"claude exited {returncode} with result {subtype!r}"
    if not init_seen:
        return "no init event, so the run's skill inventory is unknown"
    if arm == "without" and available:
        return f"the without arm can see Falcon skills: {available}"
    if arm == "without" and loaded:
        return f"the without arm loaded Falcon skills: {list(loaded)}"
    if arm == "without" and on_disk:
        return f"the without arm could load Falcon skill files: {list(on_disk)}"
    return None


def prepare(app_src, task):
    work = Path(tempfile.mkdtemp(prefix=f"falcon-eval-{task}-"))
    app = work / "app"
    shutil.copytree(app_src, app, symlinks=True,
                    ignore=shutil.ignore_patterns(".git", ".falcon-data", ".dart_tool", "integration_test"))
    subprocess.run(["git", "init", "-q"], cwd=app, check=True)
    subprocess.run(["git", "add", "-A"], cwd=app, check=True)
    subprocess.run(["git", "-c", "user.email=e@x", "-c", "user.name=eval", "commit", "-qm", "base"], cwd=app, check=True)
    setup = TASKS[task].get("setup")
    if setup:
        setup(app)
    return work, app


def run_arm(task, arm, app, mcp_config, model, max_turns, budget):
    cmd = [
        "claude", "-p", TASKS[task]["prompt"],
        "--model", model, "--output-format", "stream-json", "--verbose",
        "--max-turns", str(max_turns), "--max-budget-usd", str(budget),
        "--mcp-config", str(mcp_config), "--strict-mcp-config",
        "--permission-mode", "dontAsk", "--allowedTools", *ALLOWED,
    ]
    if arm == "with":
        cmd += ["--plugin-dir", str(REPO / "plugin")]
    started = time.time()
    proc = subprocess.run(cmd, cwd=app, capture_output=True, text=True, timeout=1800)
    calls, skills, text, cost, turns, subtype, available = [], [], "", None, None, None, []
    finished = init_seen = False
    skill_calls, loaded = {}, []
    on_disk = falcon_skill_files(app, Path.home()) if arm == "without" else []
    for line in proc.stdout.splitlines():
        try:
            ev = json.loads(line)
        except json.JSONDecodeError:
            continue
        if ev.get("type") == "system" and ev.get("subtype") == "init":
            init_seen = isinstance(ev.get("skills"), list)
            available = [str(s) for s in ev.get("skills") or [] if "falcon" in str(s)]
            if arm == "without":
                on_disk += plugin_falcon_skills(p.get("path", "") for p in ev.get("plugins") or [])
        if ev.get("type") == "user":
            # A Skill call that succeeded is proof the skill was loadable.
            for block in ev.get("message", {}).get("content", []) or []:
                if isinstance(block, dict) and block.get("type") == "tool_result":
                    skill = skill_calls.get(block.get("tool_use_id"))
                    if skill and "falcon" in skill and not block.get("is_error"):
                        loaded.append(skill)
        if ev.get("type") == "assistant":
            for block in ev.get("message", {}).get("content", []):
                if block.get("type") == "tool_use":
                    name, inp = block["name"], block.get("input", {})
                    if name == "Skill":
                        skills.append(inp.get("skill") or inp.get("command") or json.dumps(inp))
                        skill_calls[block.get("id")] = str(skills[-1])
                    calls.append((re.sub(r"^mcp__falcon__", "", name), inp))
        elif ev.get("type") == "result":
            finished = True
            text = ev.get("result") or ""
            cost, turns, subtype = ev.get("total_cost_usd"), ev.get("num_turns"), ev.get("subtype")
    base = {"task": task, "arm": arm, "model": model, "falcon_skills_available": available,
            "seconds": round(time.time() - started), "stderr_tail": proc.stderr[-500:]}
    problem = run_problem(arm, proc.returncode, finished, subtype, init_seen, available, loaded, on_disk)
    if problem:
        return {**base, "error": problem, "score": None, "checks": {}}
    results = {name: bool(fn(calls, text, app)) for name, fn in TASKS[task]["checks"].items()}
    return {
        **base,
        "score": sum(results.values()) / len(results), "checks": results,
        "skills_invoked": skills, "tool_sequence": [t for t, _ in calls],
        "cost_usd": cost, "turns": turns, "end": subtype, "final_text": text[-3000:],
    }


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--app", required=True, help="Flutter calculator app to copy for each run (with macos/)")
    p.add_argument("--mcp", required=True, help="falcon-mcp binary to use in both arms")
    p.add_argument("--model", default="claude-sonnet-5-5")
    p.add_argument("--tasks", default=",".join(TASKS))
    p.add_argument("--arms", default="with,without")
    p.add_argument("--max-turns", type=int, default=60)
    p.add_argument("--budget", type=float, default=4.0, help="max USD per run")
    p.add_argument("--out", required=True)
    a = p.parse_args()

    mcp_config = Path(tempfile.mkdtemp()) / "mcp.json"
    mcp_config.write_text(json.dumps({"mcpServers": {"falcon": {"command": str(Path(a.mcp).resolve()), "args": []}}}))
    out = Path(a.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    results = json.loads(out.read_text()) if out.exists() else []
    for task in a.tasks.split(","):
        for arm in a.arms.split(","):
            work, app = prepare(Path(a.app), task)
            print(f"→ {task} / {arm}", flush=True)
            r = run_arm(task, arm, app, mcp_config, a.model, a.max_turns, a.budget)
            if r.get("error"):
                print(f"  ERROR {r['error']}", flush=True)
            else:
                print(f"  score {r['score']:.2f}  {r['checks']}  skills={r['skills_invoked']}  "
                      f"turns={r['turns']} cost={r['cost_usd']} {r['seconds']}s {r['end']}", flush=True)
            results.append(r)
            out.write_text(json.dumps(results, indent=1))
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
