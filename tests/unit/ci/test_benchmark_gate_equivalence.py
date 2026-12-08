"""Exercise the frozen gate and the replacement against the same Git fixtures."""

import copy
import json
from pathlib import Path
import subprocess
import types
import unittest

from tests.unit.ci import test_benchmark_tag as fixtures

GATE, ROOT = fixtures.GATE, fixtures.ROOT

BASE = "f7513c5d42d458ae821e047af1a0704655f01e71"


def old_gate():
    code = subprocess.check_output(
        ["git", "show", BASE + ":scripts/check_benchmark_tag.py"], cwd=ROOT
    )
    module = types.ModuleType("frozen_benchmark_gate")
    module.__file__ = str(ROOT / "scripts/check_benchmark_tag.py")
    exec(compile(code, module.__file__, "exec"), module.__dict__)
    return module


class GateEquivalenceTests(unittest.TestCase):
    def fixture(self):
        fixture = fixtures.BenchmarkTagGateTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        fixture.tag()
        return fixture

    def test_both_gates_accept_identical_valid_evidence(self):
        f = self.fixture()
        f.reports()
        self.assertIn(f.measured, old_gate().check(f.root))
        self.assertIn(f.measured, GATE.check(f.root))

    def test_both_gates_refuse_required_mutations(self):
        def floor(p):
            for run in p["cases"]["write"]["runs"]["sc-runtime"]:
                run["interval_rates"] = [139999] * 10

        def reference(p):
            for run in p["cases"]["write"]["runs"]["atm-core"]:
                run["interval_rates"] = [140001] * 10

        def missing(p):
            p["cases"]["write"]["runs"]["sc-runtime"].pop()

        for name in (
            "floor",
            "wrong-host",
            "modified-after-publish",
            "missing-run",
            "reference-faster",
            "later-failure",
        ):
            with self.subTest(mutation=name):
                f = self.fixture()
                f.reports(
                    bad={
                        "floor": floor,
                        "reference-faster": reference,
                        "missing-run": missing,
                    }.get(name),
                    hook_bad=(lambda p: p.update(host="wrong-host"))
                    if name == "wrong-host"
                    else None,
                )
                if name == "modified-after-publish":
                    path = next(
                        (f.root / "docs/benchmarks/phase-h").glob("**/samples.jsonl")
                    )
                    path.write_text(path.read_text() + "\n")
                    f.commit("mutated publication")
                if name == "later-failure":
                    source = next(
                        (f.root / GATE.SQLITE_REPORTS).glob("*.campaign.json")
                    )
                    payload = json.loads(source.read_text())
                    payload.update(passed=False, status="FAIL")
                    target = str(source.relative_to(f.root)).replace(
                        "20260101", "20260102"
                    )
                    f.write(target, json.dumps(payload))
                    f.commit("later failed campaign")
                    f.publish_data()
                for gate in (old_gate(), GATE):
                    with self.assertRaises(gate.GateError):
                        gate.check(f.root)

    def test_same_campaign_uses_explicit_revision_not_filename(self):
        f = self.fixture()
        f.reports()
        path = next((f.root / "site/benchmarks/hook").glob("*.json"))
        report = json.loads(path.read_text())
        # Lexically earlier path must win by revision, then fail validation.
        report["revision"] = 2
        report["provenance"]["host"] = "wrong-host"
        f.write("site/benchmarks/hook/000-correction.json", json.dumps(report))
        f.commit("newer failed correction")
        with self.assertRaisesRegex(GATE.GateError, "wrong provenance"):
            GATE.check(f.root)

    def test_unresolvable_source_blob_fails_closed(self):
        f = self.fixture()
        f.reports()
        path = next((f.root / "site/benchmarks/hook").glob("*.json"))
        report = json.loads(path.read_text())
        report["source"]["files"][0]["blob"] = "0" * 40
        report["revision"] = 2
        f.write("site/benchmarks/hook/000-correction.json", json.dumps(report))
        f.commit("bad history locator")
        with self.assertRaisesRegex(GATE.GateError, "blob or SHA256"):
            GATE.check(f.root)
