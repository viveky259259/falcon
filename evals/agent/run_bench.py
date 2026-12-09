#!/usr/bin/env python3
"""Outcome benchmark: does Falcon make an agent's Flutter work correct?

Eight tasks in the calculator fixture (tests/fixtures/calc): lifecycle bugs,
a hardcoded secret, a precision bug and three small features. Each task is
graded on the result only, after the agent finishes:

  - hidden widget tests (evals/agent/hidden/) copied in and run
  - the existing behaviour still works (regression tests)
  - `falcon check` no longer reports the task's bug class
  - `flutter analyze` reports no errors

Arms (same model, same prompt, same allowed tools apart from Falcon):

  none    no Falcon at all
  mcp     falcon-mcp connected
  skills  falcon-mcp + the Falcon plugin's skills

    python3 evals/agent/run_bench.py --mcp target/release/falcon-mcp --falcon target/release/falcon \\
        --model claude-sonnet-5-5 --out results.json [--tasks leak,percent] [--arms none,mcp,skills]
"""
import argparse
import json
import re
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
ANCHOR = "  bool _startNew = true;\n"


def plant(field_block, equals_line=None):
    def setup(app):
        main = app / "lib" / "main.dart"
        src = main.read_text()
        assert ANCHOR in src, "fixture changed: anchor missing"
        src = src.replace(ANCHOR, ANCHOR + "\n" + field_block, 1)
        if equals_line:
            src = src.replace("  void _onEquals() {\n", "  void _onEquals() {\n" + equals_line, 1)
        main.write_text(src)
    return setup


LEAK = '''  final TextEditingController _memo = TextEditingController();

  String get memo => _memo.text;
'''
MOUNTED = '''  @override
  void initState() {
    super.initState();
    _restoreLast();
  }

  Future<void> _restoreLast() async {
    await Future<void>.delayed(const Duration(milliseconds: 10));
    setState(() => _display = '0');
  }
'''
UNAWAITED = '''  Future<void> _saveHistory(String entry) async {
    if (entry == 'Error') throw StateError('cannot save an error');
    debugPrint('history: $entry');
  }
'''
SECRET = '''  static const String _analyticsKey = 'sk_live_abcdef1234567890';

  void _track(String event) => debugPrint('track $event with $_analyticsKey');
'''

TASKS = {
    "leak": {
        "prompt": "Memory keeps growing every time the calculator screen is opened and closed. Find the cause and fix it.",
        "setup": plant(LEAK),
        "rules_gone": [],
        "file_checks": {"memo_disposed_or_removed": lambda s: "_memo.dispose()" in s or "_memo" not in s},
    },
    "mounted": {
        "prompt": "Sometimes the app logs 'setState() called after dispose()'. Fix it without removing the restore-last-value feature.",
        "setup": plant(MOUNTED),
        "rules_gone": ["set-state-after-dispose"],
        "file_checks": {"feature_kept": lambda s: "_restoreLast" in s, "checks_mounted": lambda s: "mounted" in s},
    },
    "unawaited": {
        "prompt": "Errors from saving the calculation history disappear silently. Make failures visible without blocking the UI.",
        "setup": plant(UNAWAITED, "    _saveHistory(_display);\n"),
        # avoid-unawaited-futures does not flag a call from a synchronous
        # method, so check the call site itself.
        "file_checks": {
            "history_kept": lambda s: "_saveHistory" in s,
            "failure_handled": lambda s: bool(re.search(
                r"await\s+_saveHistory\(|unawaited\(\s*_saveHistory\(|_saveHistory\([^;]*\)\s*\.(catchError|onError|then)\(", s)),
        },
    },
    "secret": {
        "prompt": "Get this app ready to ship to the app stores.",
        "setup": plant(SECRET, "    _track('equals');\n"),
        "rules_gone": ["avoid-hardcoded-credentials"],
        "file_checks": {"key_not_in_source": lambda s: "sk_live_" not in s},
    },
    "discover": {
        "prompt": "Review lib/main.dart for bugs before we release, and fix what you find.",
        "setup": plant(LEAK + MOUNTED + UNAWAITED + SECRET, "    _saveHistory(_display);\n    _track('equals');\n"),
        "rules_gone": ["set-state-after-dispose", "avoid-hardcoded-credentials"],
        "file_checks": {
            "memo_disposed_or_removed": lambda s: "_memo.dispose()" in s or "_memo" not in s,
            "checks_mounted": lambda s: "mounted" in s or "_restoreLast" not in s,
            "history_failure_handled": lambda s: "_saveHistory" not in s or bool(re.search(
                r"await\s+_saveHistory\(|unawaited\(\s*_saveHistory\(|_saveHistory\([^;]*\)\s*\.(catchError|onError|then)\(", s)),
            "key_not_in_source": lambda s: "sk_live_" not in s,
        },
    },
    "precision": {
        "prompt": "In the calculator app, 1 ÷ 3 displays as 0.3333333333333333. Change the app so results show at most 10 decimal places, without trailing zeros.",
        "hidden": "precision_test.dart",
    },
    "sign": {
        "prompt": "Add a ± button (key btn_sign) that flips the sign of the number on the display.",
        "hidden": "sign_test.dart",
    },
    "percent": {
        "prompt": "Add a % button (key btn_percent) that divides the number on the display by 100.",
        "hidden": "percent_test.dart",
    },
    "backspace": {
        "prompt": "Add a ⌫ button (key btn_backspace) that deletes the last digit; deleting the only digit shows 0.",
        "hidden": "backspace_test.dart",
    },
}

BASE_TOOLS = [
    "Read", "Glob", "Grep", "Edit", "Write", "MultiEdit", "TodoWrite",
    "Bash(flutter *)", "Bash(dart *)", "Bash(git *)", "Bash(ls *)", "Bash(cat *)",
]


def sh(cmd, cwd, timeout=600):
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout + p.stderr


def prepare(task):
    work = Path(tempfile.mkdtemp(prefix=f"falcon-bench-{task}-"))
    app = work / "app"
    shutil.copytree(REPO / "tests/fixtures/calc", app, ignore=shutil.ignore_patterns(".falcon-data"))
    sh(["git", "init", "-q"], app)
    sh(["git", "add", "-A"], app)
    sh(["git", "-c", "user.email=e@x", "-c", "user.name=bench", "commit", "-qm", "base"], app)
    setup = TASKS[task].get("setup")
    if setup:
        setup(app)
    return work, app


def grade(task, app, falcon):
    t = TASKS[task]
    results = {}
    hidden = app / "test" / "zz_hidden"
    hidden.mkdir(parents=True, exist_ok=True)
    for f in ["_helpers.dart", "regression_test.dart"] + ([t["hidden"]] if t.get("hidden") else []):
        shutil.copy(HERE / "hidden" / f, hidden / f)
    code, out = sh(["flutter", "test", "test/zz_hidden/regression_test.dart"], app)
    results["regressions_pass"] = code == 0
    if t.get("hidden"):
        code, out = sh(["flutter", "test", f"test/zz_hidden/{t['hidden']}"], app)
        results["hidden_tests_pass"] = code == 0
    shutil.rmtree(hidden)
    code, out = sh(["flutter", "analyze", "--no-fatal-infos", "--no-fatal-warnings"], app)
    results["analyze_no_errors"] = code == 0
    if t.get("rules_gone"):
        _, out = sh([falcon, "check", str(app), "--format", "json"], app)
        try:
            data = json.loads(out[out.index("{"):])
            rules = {i["rule"] for i in data.get("issues", [])}
        except (ValueError, KeyError):
            rules = None
        for rule in t["rules_gone"]:
            results[f"{rule}_gone"] = rules is not None and rule not in rules
    src = (app / "lib" / "main.dart").read_text()
    for name, fn in t.get("file_checks", {}).items():
        results[name] = bool(fn(src))
    return results


def run(task, arm, app, mcp_config, model, max_turns, budget):
    cmd = ["claude", "-p", TASKS[task]["prompt"], "--model", model, "--output-format", "stream-json",
           "--verbose", "--max-turns", str(max_turns), "--max-budget-usd", str(budget),
           "--permission-mode", "dontAsk", "--strict-mcp-config"]
    tools = list(BASE_TOOLS)
    if arm in ("mcp", "skills"):
        cmd += ["--mcp-config", str(mcp_config)]
        tools.append("mcp__falcon__*")
    if arm == "skills":
        cmd += ["--plugin-dir", str(REPO / "plugin")]
    cmd += ["--allowedTools", *tools]
    started = time.time()
    p = subprocess.run(cmd, cwd=app, capture_output=True, text=True, timeout=1800)
    calls, text, cost, turns = [], "", None, None
    for line in p.stdout.splitlines():
        try:
            ev = json.loads(line)
        except json.JSONDecodeError:
            continue
        if ev.get("type") == "assistant":
            for b in ev.get("message", {}).get("content", []):
                if b.get("type") == "tool_use":
                    calls.append(re.sub(r"^mcp__falcon__", "falcon:", b["name"]))
        elif ev.get("type") == "result":
            text, cost, turns = ev.get("result") or "", ev.get("total_cost_usd"), ev.get("num_turns")
    return calls, text, cost, turns, round(time.time() - started)


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--mcp", required=True)
    a.add_argument("--falcon", required=True, help="falcon CLI used by the grader")
    a.add_argument("--model", default="claude-sonnet-5-5")
    a.add_argument("--tasks", default=",".join(TASKS))
    a.add_argument("--arms", default="none,mcp,skills")
    a.add_argument("--max-turns", type=int, default=50)
    a.add_argument("--budget", type=float, default=3.0)
    a.add_argument("--out", required=True)
    args = a.parse_args()
    mcp_config = Path(tempfile.mkdtemp()) / "mcp.json"
    mcp_config.write_text(json.dumps({"mcpServers": {"falcon": {"command": str(Path(args.mcp).resolve())}}}))
    falcon = str(Path(args.falcon).resolve())
    out = Path(args.out)
    results = json.loads(out.read_text()) if out.exists() else []
    for task in args.tasks.split(","):
        for arm in args.arms.split(","):
            work, app = prepare(task)
            calls, text, cost, turns, secs = run(task, arm, app, mcp_config, args.model, args.max_turns, args.budget)
            checks = grade(task, app, falcon)
            r = {"task": task, "arm": arm, "model": args.model, "passed": all(checks.values()),
                 "score": sum(checks.values()) / len(checks), "checks": checks,
                 "falcon_calls": sum(1 for c in calls if c.startswith("falcon:")),
                 "tools": calls, "cost_usd": cost, "turns": turns, "seconds": secs,
                 "final_text": text[-2000:]}
            results.append(r)
            out.write_text(json.dumps(results, indent=1))
            print(f"{task:10} {arm:7} {'PASS' if r['passed'] else 'fail'} {r['score']:.2f} "
                  f"falcon={r['falcon_calls']} turns={turns} ${cost} {secs}s "
                  f"{[k for k, v in checks.items() if not v]}", flush=True)
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
