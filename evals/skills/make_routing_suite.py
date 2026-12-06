#!/usr/bin/env python3
"""Build a `claude plugin eval` suite for skill routing from routing.json.

`claude plugin eval` reads cases from a folder inside the plugin, and the
shipped plugin should not carry eval cases, so this writes a throwaway copy
of plugin/ with the cases under evals/routing/:

    python3 evals/skills/make_routing_suite.py --out /tmp/falcon-eval-plugin
    claude plugin eval /tmp/falcon-eval-plugin --eval-dir evals/routing \\
        --ablation none --runs 2 --scaffold --no-publish --trust-plugin

Each case runs in a copy of the calculator fixture (tests/fixtures/calc) and
passes when the Skill tool is called with an expected skill, or, for a case
that expects none, when no Falcon skill is called.
"""
import argparse
import json
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]


def skill_pattern(names):
    alternatives = "|".join(names)
    return r'"skill"\s*:\s*"(?:falcon:)?(?:' + alternatives + r')"'


def write_case(root, case, runs, max_turns, model):
    case_dir = root / case["id"]
    graders = case_dir / "graders"
    graders.mkdir(parents=True)
    front = [
        "---",
        f"name: {case['id']}",
        f"tags: [routing, {case['expect'][0] if case['expect'] else 'none'}]",
        f"runs: {runs}",
        f"max_turns: {max_turns}",
        "timeout_seconds: 180",
        "allowed_tools: [Skill, Read, Glob, Grep]",
    ]
    if model:
        front.append(f"model: {model}")
    front.append("---")
    (case_dir / "prompt.md").write_text("\n".join(front) + "\n" + case["prompt"] + "\n")
    scaffold = case_dir / "scaffold.sh"
    # A realistic repo: main with the app, a feature branch with one
    # committed change and one uncommitted change.
    scaffold.write_text(
        "#!/bin/sh\nset -e\n"
        f"cp -R '{REPO}/tests/fixtures/calc/.' .\n"
        "rm -rf .falcon-data\n"
        "git init -q -b main\n"
        "git add -A && git -c user.email=e@x -c user.name=dev commit -qm 'Calculator app'\n"
        "git checkout -q -b feature/memory\n"
        "sed -i.bak 's/bool _startNew = true;/bool _startNew = true;\\n  double _memory = 0;/' lib/main.dart && rm -f lib/main.dart.bak\n"
        "git -c user.email=e@x -c user.name=dev commit -qam 'Add memory value'\n"
        "echo '// TODO: memory buttons' >> lib/main.dart\n"
    )
    scaffold.chmod(0o755)
    (case_dir / "case.yaml").write_text(
        'schema_version: "1.1"\ncontext:\n  scaffold_script: scaffold.sh\n'
    )
    if case["expect"]:
        grader = (
            "---\ntype: tool_used\ntool: Skill\n"
            f"input_match: '{skill_pattern(case['expect'])}'\n"
            "min: 1\n---\n"
            f"The {' or '.join(case['expect'])} skill was invoked.\n"
        )
    else:
        grader = (
            "---\ntype: tool_used\ntool: Skill\n"
            f"input_match: '{skill_pattern(['falcon-[a-z-]+'])}'\n"
            "min: 0\nmax: 0\narm: both\n---\n"
            "No Falcon skill was invoked.\n"
        )
    (graders / "skill.md").write_text(grader)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, help="where to write the plugin copy")
    parser.add_argument("--runs", type=int, default=2)
    parser.add_argument("--max-turns", type=int, default=4)
    parser.add_argument("--model", default="", help="model for every case (default: eval's)")
    parser.add_argument("--only", default="", help="comma-separated case ids")
    parser.add_argument("--plugin", default=str(REPO / "plugin"), help="plugin folder to test (default: plugin/)")
    args = parser.parse_args()

    out = Path(args.out).resolve()
    source = Path(args.plugin).resolve()
    if out == source or source.is_relative_to(out) or out.is_relative_to(source):
        parser.error(f"--out {out} overlaps the plugin being copied ({source}); pick a separate folder")
    if out.exists():
        shutil.rmtree(out)
    shutil.copytree(source, out)
    suite = out / "evals" / "routing"
    cases = json.loads((HERE / "routing.json").read_text())["cases"]
    only = set(filter(None, args.only.split(",")))
    for case in cases:
        if not only or case["id"] in only:
            write_case(suite, case, args.runs, args.max_turns, args.model)
    print(f"wrote {len(list(suite.iterdir()))} cases to {suite}")


if __name__ == "__main__":
    main()
