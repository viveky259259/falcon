#!/usr/bin/env python3
"""Turn a 50-feature run's results.jsonl into RESULTS.md.

    python3 evals/features/report.py /tmp/feat-run/results.jsonl > evals/features/RESULTS.md
"""
import json
import statistics
import sys


def main(path):
    rs = [json.loads(l) for l in open(path)]
    n = len(rs)
    acc = sum(r["accepted"] for r in rs)
    regress = [(r["n"], r["regressions"]) for r in rs if r["regressions"]]
    costs = [r["agent"]["cost_usd"] or 0 for r in rs]
    secs = [r["agent"]["seconds"] for r in rs]
    calls = [r["agent"]["falcon_calls"] for r in rs]
    tools = {}
    for r in rs:
        for t in r["agent"]["falcon_tools"]:
            tools[t] = tools.get(t, 0) + 1
    skills = sum(1 for r in rs if any("falcon-dev-loop" in (s or "") for s in r["agent"]["skills"]))
    runtime = [(r["n"], r["runtime"]) for r in rs if r.get("runtime")]
    first, last = rs[0], rs[-1]
    out = []
    w = out.append
    w("# 50-feature benchmark: results\n")
    w(f"One calculator app grew through {n} features, each built by Claude Code (Sonnet 5.5) with the Falcon plugin's skills and `falcon-mcp`, and measured after every feature. Method: [README](README.md).\n")
    w("## Summary\n")
    w("| | |\n|---|---|")
    w(f"| Features accepted (hidden test passed) | **{acc}/{n}** |")
    w(f"| Features that broke an earlier feature | **{len(regress)}**{(' ' + '— ' + ', '.join(f'#{k}: {v}' for k, v in regress)) if regress else ''} |")
    w(f"| Accessibility checks passing after the last feature | {last['a11y_passed']}/{last['a11y_passed'] + last['a11y_failed']} (contrast, Android and iOS tap targets, labels, 200% text) |")
    w(f"| Falcon score | {first['score']} → {last['score']} |")
    w(f"| Falcon findings (error / warning / info) | {first['falcon']['error']}/{first['falcon']['warning']}/{first['falcon']['info']} → {last['falcon']['error']}/{last['falcon']['warning']}/{last['falcon']['info']} |")
    w(f"| `flutter analyze` errors after the last feature | {last['analyze_errors']} |")
    w(f"| Code | {first['architecture']['lib_lines']} → {last['architecture']['lib_lines']} lines in {last['architecture']['lib_files']} file(s); largest `{last['architecture']['largest_file'][0]}` {last['architecture']['largest_file'][1]} lines |")
    w(f"| Hard-coded colours / font sizes / paddings outside a theme | {last['design']['hardcoded_colors']} / {last['design']['hardcoded_font_sizes']} / {last['design']['hardcoded_paddings']} (theme references: {last['design']['theme_refs']}) |")
    if runtime:
        heaps = [(k, v.get("heap_after_gc_mb")) for k, v in runtime if v.get("heap_after_gc_mb")]
        if heaps:
            w(f"| Heap after GC (macOS, debug, fixed flow) | {heaps[0][1]} MB (#{heaps[0][0]}) → {heaps[-1][1]} MB (#{heaps[-1][0]}) |")
        exc = [v.get("runtime_exceptions") for _, v in runtime if v.get("runtime_exceptions") is not None]
        w(f"| Flutter exceptions during the flows | {sum(exc) if exc else 'n/a'} |")
        nets = [(k, v.get("network_requests"), v.get("mock_server_hits")) for k, v in runtime if k >= 42]
        if nets:
            w("| Network per flow, once the converter exists (#42 on) | " + "; ".join(f"#{k}: {req} seen by Falcon / {hits} at the server" for k, req, hits in nets) + " |")
    w(f"| Agent cost | ${sum(costs):.2f} total, ${statistics.median(costs):.2f} median per feature |")
    w(f"| Agent time | {sum(secs) / 60:.0f} min total, {statistics.median(secs):.0f} s median per feature |")
    w(f"| Falcon tool calls | {sum(calls)} total, {statistics.median(calls):.0f} median per feature; `falcon-dev-loop` loaded for {skills}/{n} features |")
    w(f"| Falcon tools used (features using each) | " + ", ".join(f"`{t}` {c}" for t, c in sorted(tools.items(), key=lambda kv: -kv[1])) + " |")
    w("\n## Per feature\n")
    w("| # | Feature | Accepted | Regressions | a11y | Score | Warnings | Lines | Falcon calls | Cost | Time | Heap MB |")
    w("|---|---|---|---|---|---|---|---|---|---|---|---|")
    for r in rs:
        heap = (r.get("runtime") or {}).get("heap_after_gc_mb", "")
        w(f"| {r['n']} | `{r['id']}` | {'✓' if r['accepted'] else '✗'} | {len(r['regressions']) or ''} | "
          f"{r['a11y_passed']}/{r['a11y_passed'] + r['a11y_failed']} | {r['score']} | {r['falcon']['warning']} | "
          f"{r['architecture']['lib_lines']} | {r['agent']['falcon_calls']} | ${r['agent']['cost_usd'] or 0:.2f} | "
          f"{r['agent']['seconds']}s | {heap} |")
    print("\n".join(out))


if __name__ == "__main__":
    main(sys.argv[1])
