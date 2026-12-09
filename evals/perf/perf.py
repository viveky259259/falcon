#!/usr/bin/env python3
"""End-to-end latency of falcon-mcp and falcon-lsp, as a client sees them.

    python3 evals/perf/perf.py --bin target/release --out perf.json [--runtime]

MCP: spawn to initialize, tools/list, lint_file cold and warm (small and
2,000-line files), review and score on the calculator fixture and on a
generated 200-file project; with --runtime, run_app on flutter-tester and
widget_tree, a tap, a 6-tap steps batch, app_metrics memory.
LSP: initialize, didOpen to diagnostics (small and large file), a burst of
keystrokes (didChange every 30 ms) to the final diagnostics and how many
analyses were published, and the server's RSS with 200 files open.
"""
import argparse
import json
import os
import shutil
import statistics
import subprocess
import tempfile
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
CALC = REPO / "tests/fixtures/calc"


def ms(t):
    return round((time.perf_counter() - t) * 1000, 1)


def corpus(root):
    """The calc fixture, a 200-file project made of its code, and a 2,000-line file."""
    calc = root / "calc"
    shutil.copytree(CALC, calc, ignore=shutil.ignore_patterns(".falcon-data"))
    src = (CALC / "lib/main.dart").read_text()
    big = root / "big"
    (big / "lib").mkdir(parents=True)
    (big / "pubspec.yaml").write_text("name: big\nenvironment:\n  sdk: ^3.5.0\ndependencies:\n  flutter:\n    sdk: flutter\n")
    for i in range(200):
        (big / "lib" / f"f{i}.dart").write_text(src.replace("Calc", f"Calc{i}").replace("main()", f"main{i}()"))
    body = src.split("\n", 2)[2]  # drop the import line
    large = "import 'package:flutter/material.dart';\n" + "\n".join(
        body.replace("Calc", f"Calc{i}").replace("main()", f"main{i}()") for i in range(8))
    (calc / "lib/large.dart").write_text(large)
    return calc, big


# ── MCP ────────────────────────────────────────────────────────────────
class Mcp:
    def __init__(self, binary, env=None):
        t = time.perf_counter()
        self.p = subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, text=True, bufsize=1, env=env)
        self.i = 0
        self.req("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "perf", "version": "1"}})
        self.init_ms = ms(t)

    def req(self, method, params):
        self.i += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.i, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        while True:
            m = json.loads(self.p.stdout.readline())
            if m.get("id") == self.i:
                return m

    def call(self, name, args):
        t = time.perf_counter()
        m = self.req("tools/call", {"name": name, "arguments": args})
        took = ms(t)
        res = m.get("result", {})
        ok = not res.get("isError") and "error" not in m
        return took, ok, res

    def close(self):
        self.p.stdin.close()
        self.p.wait(timeout=60)


def timed(fn, n):
    samples = [fn() for _ in range(n)]
    return {"median_ms": round(statistics.median(samples), 1), "max_ms": max(samples), "n": n}


def mcp_perf(bin_dir, calc, big, runtime):
    out = {}
    cache = tempfile.mkdtemp()
    env = dict(os.environ, FALCON_MCP_CACHE_DIR=cache)
    inits = []
    for _ in range(5):
        m = Mcp(str(bin_dir / "falcon-mcp"), env)
        inits.append(m.init_ms)
        m.close()
    out["initialize"] = {"median_ms": statistics.median(inits), "max_ms": max(inits), "n": 5}
    m = Mcp(str(bin_dir / "falcon-mcp"), env)
    t = time.perf_counter()
    m.req("tools/list", {})
    out["tools_list_ms"] = ms(t)
    for label, f in (("small", calc / "lib/main.dart"), ("large", calc / "lib/large.dart")):
        shutil.rmtree(cache, ignore_errors=True)
        out[f"lint_file_{label}_cold_ms"] = m.call("lint_file", {"file_path": str(f)})[0]
        out[f"lint_file_{label}_warm"] = timed(lambda: m.call("lint_file", {"file_path": str(f)})[0], 10)
    for label, proj in (("calc", calc), ("big200", big)):
        out[f"review_{label}"] = timed(lambda: m.call("review", {"path": str(proj)})[0], 3)
        out[f"score_{label}"] = timed(lambda: m.call("score", {"path": str(proj)})[0], 3)
    if runtime:
        took, ok, res = m.call("run_app", {"path": str(calc), "device": "flutter-tester", "timeout_secs": 600})
        out["run_app_flutter_tester_ms"] = took if ok else f"failed: {json.dumps(res)[:200]}"
        if ok:
            out["widget_tree"] = timed(lambda: m.call("widget_tree", {})[0], 5)
            out["interact_tap"] = timed(lambda: m.call("interact", {"action": "tap", "find": {"key": "btn_1"}})[0], 5)
            steps = [{"action": "tap", "find": {"key": k}} for k in ["btn_clear", "btn_1", "btn_2", "btn_plus", "btn_3", "btn_equals"]]
            out["interact_steps6"] = timed(lambda: m.call("interact", {"action": "steps", "steps": steps})[0], 3)
            out["app_metrics_memory"] = timed(lambda: m.call("app_metrics", {"kind": "memory"})[0], 3)
            m.call("stop_app", {})
    m.close()
    shutil.rmtree(cache, ignore_errors=True)
    return out


# ── LSP ────────────────────────────────────────────────────────────────
class Lsp:
    def __init__(self, binary):
        self.p = subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.i = 0
        self.diags = []  # (time, uri, count)
        self.responses = {}
        self.lock = threading.Condition()
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        while True:
            header = b""
            while not header.endswith(b"\r\n\r\n"):
                ch = self.p.stdout.read(1)
                if not ch:
                    return
                header += ch
            length = int([l for l in header.decode().split("\r\n") if l.lower().startswith("content-length")][0].split(":")[1])
            msg = json.loads(self.p.stdout.read(length))
            with self.lock:
                if msg.get("method") == "textDocument/publishDiagnostics":
                    self.diags.append((time.perf_counter(), msg["params"]["uri"], len(msg["params"]["diagnostics"])))
                elif "id" in msg and "method" not in msg:
                    self.responses[msg["id"]] = msg
                self.lock.notify_all()

    def send(self, msg):
        body = json.dumps(msg).encode()
        self.p.stdin.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
        self.p.stdin.flush()

    def request(self, method, params):
        self.i += 1
        msg = {"jsonrpc": "2.0", "id": self.i, "method": method}
        if params is not None:  # shutdown and exit take no params at all
            msg["params"] = params
        self.send(msg)
        with self.lock:
            self.lock.wait_for(lambda: self.i in self.responses, timeout=30)
            return self.responses.get(self.i)

    def notify(self, method, params):
        msg = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            msg["params"] = params
        self.send(msg)

    def wait_diags(self, uri, after, settle=0.4, timeout=30):
        """Time of the last diagnostics for `uri` after `after`, once none arrive for `settle` seconds."""
        deadline = time.perf_counter() + timeout
        last = None
        while time.perf_counter() < deadline:
            with self.lock:
                hits = [d for d in self.diags if d[1] == uri and d[0] >= after]
            if hits and hits[-1][0] != last:
                last = hits[-1][0]
            elif last and time.perf_counter() - last > settle:
                break
            time.sleep(0.01)
        with self.lock:
            return [d for d in self.diags if d[1] == uri and d[0] >= after]

    def rss_mb(self):
        out = subprocess.run(["ps", "-o", "rss=", "-p", str(self.p.pid)], capture_output=True, text=True).stdout.strip()
        return round(int(out) / 1024, 1) if out else None

    def close(self):
        """Shut down; return seconds until the process exited (killed after 15 s)."""
        t = time.perf_counter()
        self.request("shutdown", None)
        self.notify("exit", None)
        try:
            self.p.wait(timeout=15)
            return round(time.perf_counter() - t, 2)
        except subprocess.TimeoutExpired:
            self.p.kill()
            return None


def lsp_perf(bin_dir, calc, big):
    out = {}
    t = time.perf_counter()
    lsp = Lsp(str(bin_dir / "falcon-lsp"))
    lsp.request("initialize", {"processId": os.getpid(), "rootUri": calc.as_uri(), "capabilities": {}})
    lsp.notify("initialized", {})
    out["initialize_ms"] = ms(t)
    for label, f in (("small", calc / "lib/main.dart"), ("large", calc / "lib/large.dart")):
        uri, text = f.as_uri(), f.read_text()
        t = time.perf_counter()
        lsp.notify("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "dart", "version": 1, "text": text}})
        hits = lsp.wait_diags(uri, t)
        out[f"open_{label}_to_diagnostics_ms"] = round((hits[0][0] - t) * 1000, 1) if hits else None
        # Typing: 20 keystrokes 30 ms apart, full-document sync as editors send it.
        t0 = time.perf_counter()
        for k in range(20):
            text = text + ("x" if k % 2 else "\n")
            lsp.notify("textDocument/didChange", {"textDocument": {"uri": uri, "version": k + 2},
                                                  "contentChanges": [{"text": text}]})
            time.sleep(0.03)
        typed = time.perf_counter()
        hits = lsp.wait_diags(uri, t0)
        out[f"typing_{label}"] = {
            "analyses_published": len(hits),
            "last_keystroke_to_final_diagnostics_ms": round((hits[-1][0] - typed) * 1000, 1) if hits else None,
        }
    for i, f in enumerate(sorted((big / "lib").glob("*.dart"))):
        lsp.notify("textDocument/didOpen", {"textDocument": {"uri": f.as_uri(), "languageId": "dart", "version": 1, "text": f.read_text()}})
    t = time.perf_counter()
    time.sleep(0.5)
    lsp.wait_diags((big / "lib/f199.dart").as_uri(), 0, settle=1.0, timeout=120)
    out["open_200_files_to_last_diagnostics_ms"] = ms(t) + 500
    out["rss_mb_200_files_open"] = lsp.rss_mb()
    out["exit_after_shutdown_secs"] = lsp.close()
    return out


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--bin", required=True, help="folder with falcon-mcp and falcon-lsp")
    a.add_argument("--out", required=True)
    a.add_argument("--runtime", action="store_true", help="also measure runtime tools on flutter-tester")
    args = a.parse_args()
    root = Path(tempfile.mkdtemp(prefix="falcon-perf-"))
    calc, big = corpus(root)
    result = {"mcp": mcp_perf(Path(args.bin), calc, big, args.runtime), "lsp": lsp_perf(Path(args.bin), calc, big)}
    Path(args.out).write_text(json.dumps(result, indent=1))
    print(json.dumps(result, indent=1))
    shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    main()
