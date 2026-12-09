#!/usr/bin/env python3
"""50-feature benchmark: an agent with Falcon grows a calculator one feature
at a time, and every feature is measured.

After each feature (agent: Claude Code with the Falcon plugin's skills and
falcon-mcp), the harness records:

  acceptance   the feature's hidden widget test (evals/features/hidden/)
  regression   every earlier feature's hidden test, still passing
  a11y         Flutter's accessibility guidelines (text contrast, Android and
               iOS tap targets, labelled tap targets) and 200% text, no overflow
  static       falcon check by severity, falcon score, flutter analyze errors
  design       hard-coded colours, text sizes and paddings outside the theme
  architecture lib file count, lines, largest file
  runtime      every --runtime-every features: heap after GC on macOS after a
               fixed flow, and network requests (a local mock rates server)
  agent        cost, turns, time, Falcon tool calls, skills invoked

The agent never sees the hidden tests: they are copied in after it finishes
and removed before the next feature.

    python3 evals/features/run_features.py --app /path/to/calc --mcp target/release/falcon-mcp \\
        --falcon target/release/falcon --out /tmp/feat-run [--from 1 --to 50] [--model claude-sonnet-5-5]
"""
import argparse
import http.server
import json
import re
import shutil
import subprocess
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
HIDDEN = "test/zz_hidden"
TOOLS = ["mcp__falcon__*", "Read", "Glob", "Grep", "Edit", "Write", "MultiEdit", "TodoWrite",
         "Bash(flutter *)", "Bash(dart *)", "Bash(git *)", "Bash(ls *)", "Bash(cat *)", "Bash(mkdir *)"]
FLOW = [["btn_clear", "btn_1", "btn_2", "btn_plus", "btn_3", "btn_equals"],
        ["btn_7", "btn_divide", "btn_0", "btn_equals", "btn_clear"]]


def sh(cmd, cwd, timeout=900):
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout + p.stderr


# ── measurements ────────────────────────────────────────────────────────

def flutter_test(app, files):
    """Run hidden test files; return {file: (passed, failed)}."""
    dest = app / HIDDEN
    dest.mkdir(parents=True, exist_ok=True)
    shutil.copy(HERE / "hidden" / "_h.dart", dest / "_h.dart")
    for f in files:
        shutil.copy(HERE / "hidden" / f, dest / f)
    _, out = sh(["flutter", "test", *[f"{HIDDEN}/{f}" for f in files], "--reporter", "json"], app, timeout=1800)
    suites, tests, results = {}, {}, {}
    for line in out.splitlines():
        try:
            e = json.loads(line)
        except json.JSONDecodeError:
            continue
        t = e.get("type")
        if t == "suite":
            suites[e["suite"]["id"]] = Path(e["suite"]["path"]).name
        elif t == "testStart":
            tests[e["test"]["id"]] = (e["test"]["suiteID"], e["test"]["name"])
        elif t == "testDone" and not e.get("hidden"):
            results[e["testID"]] = e["result"] == "success"
    per = {f: [0, 0] for f in files}
    for tid, (sid, name) in tests.items():
        f = suites.get(sid)
        if f in per and tid in results and not name.startswith("loading"):
            per[f][0 if results[tid] else 1] += 1
    for f, (ok, bad) in per.items():
        if ok + bad == 0:
            per[f] = [0, 1]  # did not compile or load
    shutil.rmtree(dest)
    return {f: tuple(v) for f, v in per.items()}


def static(app, falcon):
    _, out = sh([falcon, "check", str(app), "--format", "json", "--no-graph"], app)
    counts = {"error": 0, "warning": 0, "info": 0}
    try:
        for i in json.loads(out[out.index("{"):]).get("issues", []):
            counts[str(i.get("severity", "")).lower()] = counts.get(str(i.get("severity", "")).lower(), 0) + 1
    except ValueError:
        counts = None
    _, out = sh([falcon, "score", str(app), "--json"], app)
    try:
        score = json.loads(out[out.index("{"):]).get("overall")
    except ValueError:
        score = None
    code, out = sh(["flutter", "analyze", "--no-fatal-infos", "--no-fatal-warnings"], app)
    analyze_errors = len(re.findall(r"^\s*error •", out, re.M))
    return {"falcon": counts, "score": score, "analyze_errors": analyze_errors}


def design_and_architecture(app):
    files = [p for p in (app / "lib").rglob("*.dart")]
    src = {p: p.read_text(errors="ignore") for p in files}
    all_src = "\n".join(src.values())
    theme_file = lambda p: "theme" in p.name
    non_theme = "\n".join(s for p, s in src.items() if not theme_file(p))
    lines = {str(p.relative_to(app)): s.count("\n") + 1 for p, s in src.items()}
    return {
        "design": {
            "hardcoded_colors": len(re.findall(r"\bColor\(0x|\bColors\.(?!transparent)\w+", non_theme)),
            "hardcoded_font_sizes": len(re.findall(r"fontSize:\s*[\d.]+", non_theme)),
            "hardcoded_paddings": len(re.findall(r"EdgeInsets\.\w+\(\s*[\d.]", non_theme)),
            "theme_refs": len(re.findall(r"Theme\.of\(|colorScheme\.|textTheme\.", all_src)),
        },
        "architecture": {
            "lib_files": len(files),
            "lib_lines": sum(lines.values()),
            "largest_file": max(lines.items(), key=lambda kv: kv[1]) if lines else None,
        },
    }


class Rates(http.server.BaseHTTPRequestHandler):
    hits = 0

    def do_GET(self):
        Rates.hits += 1
        body = json.dumps({"EUR": 0.9, "INR": 83.0}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


class Mcp:
    """Minimal stdio MCP client for the runtime measurements."""

    def __init__(self, binary):
        self.p = subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, text=True, bufsize=1)
        self.i = 0
        self.req("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "bench", "version": "1"}})

    def req(self, method, params):
        self.i += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.i, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        while True:
            m = json.loads(self.p.stdout.readline())
            if m.get("id") == self.i:
                return m

    def call(self, name, args):
        m = self.req("tools/call", {"name": name, "arguments": args})
        res = m.get("result", {})
        text = "\n".join(c.get("text", "") for c in res.get("content", []) if c.get("type") == "text")
        if res.get("isError") or "error" in m:
            raise RuntimeError(text or str(m.get("error")))
        return json.loads(text) if text.strip().startswith("{") else text

    def close(self):
        try:
            self.p.stdin.close()
            self.p.wait(timeout=60)
        except Exception:
            self.p.kill()


def runtime(app, mcp_bin, has_converter):
    Rates.hits = 0
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 8765), Rates)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    m = Mcp(mcp_bin)
    out = {}
    try:
        m.call("run_app", {"path": str(app), "device": "macos", "timeout_secs": 600})
        time.sleep(3)
        steps = [{"action": "tap", "find": {"key": k}} for flow in FLOW for k in flow]
        for _ in range(3):
            m.call("interact", {"path": str(app), "action": "steps", "steps": steps, "screen": "none"})
        mem = m.call("app_metrics", {"path": str(app), "kind": "memory", "gc": True})
        out["heap_after_gc_mb"] = round(mem.get("heap_usage_mb", 0), 1)
        net_steps = [{"action": "tap", "find": {"key": "btn_convert"}}, {"action": "back"}] if has_converter else steps[:6]
        net = m.call("app_metrics", {"path": str(app), "kind": "network", "duration_secs": 6, "steps": net_steps})
        out["network_requests"] = net.get("total_requests")
        out["mock_server_hits"] = Rates.hits
        logs = m.call("logs", {"path": str(app), "errors_only": True})
        lines = logs.get("lines", []) if isinstance(logs, dict) else []
        # Flutter exceptions only; stderr also carries Xcode build warnings.
        out["runtime_exceptions"] = sum(
            1 for l in lines if re.search(r"EXCEPTION CAUGHT|Unhandled Exception|Another exception", l.get("text", ""))
        )
    except Exception as e:  # report, don't abort the benchmark
        out["error"] = str(e)[:300]
    finally:
        try:
            m.call("stop_app", {"path": str(app)})
        except Exception:
            pass
        m.close()
        server.shutdown()
    return out


# ── the agent ───────────────────────────────────────────────────────────

def build_feature(app, feature, mcp_config, model, max_turns, budget):
    prompt = feature["prompt"] + " You can run the app on macos."
    cmd = ["claude", "-p", prompt, "--model", model, "--output-format", "stream-json", "--verbose",
           "--max-turns", str(max_turns), "--max-budget-usd", str(budget), "--permission-mode", "dontAsk",
           "--mcp-config", str(mcp_config), "--strict-mcp-config", "--plugin-dir", str(REPO / "plugin"),
           "--allowedTools", *TOOLS]
    started = time.time()
    p = subprocess.run(cmd, cwd=app, capture_output=True, text=True, timeout=3600)
    tools, skills, cost, turns, text, finished = [], [], None, None, "", False
    for line in p.stdout.splitlines():
        try:
            ev = json.loads(line)
        except json.JSONDecodeError:
            continue
        if ev.get("type") == "assistant":
            for b in ev.get("message", {}).get("content", []):
                if b.get("type") == "tool_use":
                    tools.append(b["name"])
                    if b["name"] == "Skill":
                        skills.append(b.get("input", {}).get("skill"))
        elif ev.get("type") == "result":
            finished = True
            cost, turns, text = ev.get("total_cost_usd"), ev.get("num_turns"), ev.get("result") or ""
    falcon = [t.split("__")[-1] for t in tools if t.startswith("mcp__falcon__")]
    return {
        "finished": finished, "cost_usd": cost, "turns": turns, "seconds": round(time.time() - started),
        "falcon_calls": len(falcon), "falcon_tools": sorted(set(falcon)), "skills": skills,
        "summary": text[-1500:],
    }


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--app", required=True, help="starting calculator app (with macos/)")
    a.add_argument("--mcp", required=True)
    a.add_argument("--falcon", required=True)
    a.add_argument("--out", required=True, help="run folder: the app evolves in <out>/app")
    a.add_argument("--model", default="claude-sonnet-5-5")
    a.add_argument("--from", dest="start", type=int, default=1)
    a.add_argument("--to", dest="end", type=int, default=50)
    a.add_argument("--runtime-every", type=int, default=5)
    a.add_argument("--max-turns", type=int, default=80)
    a.add_argument("--budget", type=float, default=5.0)
    args = a.parse_args()

    features = json.loads((HERE / "features.json").read_text())
    out = Path(args.out)
    app = out / "app"
    if not app.exists():
        out.mkdir(parents=True, exist_ok=True)
        shutil.copytree(args.app, app, ignore=shutil.ignore_patterns(".git", ".falcon-data", "build", ".dart_tool", "golden_generated"))
        sh(["git", "init", "-q"], app)
        sh(["git", "add", "-A"], app)
        sh(["git", "-c", "user.email=e@x", "-c", "user.name=bench", "commit", "-qm", "start"], app)
    mcp_config = out / "mcp.json"
    mcp_config.write_text(json.dumps({"mcpServers": {"falcon": {"command": str(Path(args.mcp).resolve())}}}))
    falcon = str(Path(args.falcon).resolve())
    results_file = out / "results.jsonl"

    for n in range(args.start, args.end + 1):
        feature = features[n - 1]
        print(f"→ {n:2} {feature['id']}", flush=True)
        agent = build_feature(app, feature, mcp_config, args.model, args.max_turns, args.budget)
        sh(["git", "add", "-A"], app)
        sh(["git", "-c", "user.email=e@x", "-c", "user.name=bench", "commit", "-qm", f"{feature['id']}"], app)
        tests = flutter_test(app, [f["test"] for f in features[:n]] + ["zz_a11y_test.dart"])
        accepted = tests[feature["test"]][1] == 0
        regressions = [f["id"] for f in features[: n - 1] if tests[f["test"]][1] > 0]
        a11y_ok, a11y_bad = tests["zz_a11y_test.dart"]
        record = {
            "n": n, "id": feature["id"], "accepted": accepted, "regressions": regressions,
            "a11y_passed": a11y_ok, "a11y_failed": a11y_bad, "agent": agent,
            **static(app, falcon), **design_and_architecture(app),
        }
        if n % args.runtime_every == 0 or n == args.end or 42 <= n <= 44:
            record["runtime"] = runtime(app, args.mcp, any(f["id"].startswith("f42") for f in features[:n]))
        with results_file.open("a") as f:
            f.write(json.dumps(record) + "\n")
        print(f"   accepted={accepted} regressions={len(regressions)} a11y={a11y_ok}/{a11y_ok + a11y_bad} "
              f"falcon={record['falcon']} score={record['score']} ${agent['cost_usd']} {agent['seconds']}s "
              f"falcon_calls={agent['falcon_calls']} runtime={record.get('runtime')}", flush=True)


if __name__ == "__main__":
    main()
