#!/usr/bin/env python3
"""Checks for run_behaviour.py's scoring guards: python3 evals/skills/test_run_behaviour.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_behaviour import added_or_changed_tests, run_problem


def test_run_problem():
    ok = dict(returncode=0, finished=True, subtype="success", init_seen=True, available=[])
    assert run_problem("with", **ok) is None
    assert run_problem("without", **ok) is None, "a clean baseline is scored"
    assert "can see Falcon skills" in run_problem("without", **{**ok, "available": ["falcon:falcon-review"]})
    assert run_problem("with", **{**ok, "available": ["falcon:falcon-review"]}) is None
    assert "without a result" in run_problem("with", **{**ok, "finished": False})
    assert "exited 1" in run_problem("with", **{**ok, "returncode": 1})
    assert "error_max_turns" in run_problem("with", **{**ok, "subtype": "error_max_turns"})
    assert "inventory is unknown" in run_problem("without", **{**ok, "init_seen": False})


def test_added_or_changed_tests():
    status = " D test/widget_test.dart\n?? integration_test/flow_test.dart\n M test/a_test.dart\nR  test/old.dart -> test/new_test.dart\n"
    assert added_or_changed_tests(status) == ["integration_test/flow_test.dart", "test/a_test.dart", "test/new_test.dart"]
    assert added_or_changed_tests(" D test/widget_test.dart\n") == []


if __name__ == "__main__":
    test_run_problem()
    test_added_or_changed_tests()
    print("ok")
