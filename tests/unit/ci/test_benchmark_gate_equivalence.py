"""Check retained guards against the frozen gate; reference acceptance is retired."""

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
                    for run in payload["cases"]["write"]["runs"]["sc-runtime"]:
                        run["errors"] = 1
                    target = str(source.relative_to(f.root)).replace(
                        "20260101", "20260102"
                    )
                    payload["raw_campaign"] = payload["raw_campaign"].replace(
                        "20260101", "20260102"
                    )
                    payload["raw_samples"] = payload["raw_samples"].replace(
                        "20260101", "20260102"
                    )
                    payload["report_html"] = "20260102T000000Z-rand-m5.html"
                    raw = {
                        k: v
                        for k, v in payload.items()
                        if k
                        not in {
                            "git_sha",
                            "raw_campaign",
                            "raw_samples",
                            "status",
                            "report_html",
                            "benchmark_tag",
                            "error",
                        }
                    }
                    f.write(payload["raw_campaign"], json.dumps(raw))
                    runs = [
                        r
                        for c in raw["cases"].values()
                        for side in c["runs"].values()
                        for r in side
                    ]
                    f.write(
                        payload["raw_samples"],
                        "".join(json.dumps(r) + "\n" for r in runs),
                    )
                    f.write(target, json.dumps(payload))
                    f.write(
                        str(Path(target).with_name(payload["report_html"])),
                        "retained failed publication",
                    )
                    f.commit("later failed campaign")
                    f.publish_data()
                for gate in (old_gate(), GATE):
                    with self.assertRaises(gate.GateError):
                        gate.check(f.root)

    def test_lowered_floor_rejects_a_newly_generated_campaign(self):
        for metric, configured in (("write", 140000), ("transaction", 24000)):
            with self.subTest(metric=metric):
                f = self.fixture()
                config_path = f.root / "release/benchmark-report.toml"
                config_path.write_text(
                    config_path.read_text().replace(
                        metric + " = " + str(configured), metric + " = 1000"
                    )
                )
                f.commit("lower unmeasured floor before campaign publication")
                f.reports()
                path = next(
                    (f.root / "site/reports/benchmark/data/sqlite").glob("*.json")
                )
                data = json.loads(path.read_text())
                self.assertEqual(
                    next(m for m in data["metrics"] if m["id"] == metric)["floor"], 1000
                )
                self.assertEqual(
                    f.git(
                        "log",
                        "--diff-filter=M",
                        "--format=%H",
                        "HEAD",
                        "--",
                        str(path.relative_to(f.root)),
                    ),
                    "",
                )
                with self.assertRaisesRegex(
                    GATE.GateError, "configured throughput floors changed"
                ):
                    GATE.check(f.root)

    def test_hook_ceiling_change_cannot_weaken_release_gate(self):
        f = self.fixture()
        f.reports()
        config_path = f.root / "release/benchmark-report.toml"
        config_path.write_text(
            config_path.read_text().replace(
                "monty = {cold = 0.5, warm = 0.25}",
                "monty = {cold = 5, warm = 2.5}",
            )
        )
        f.commit("weaken hook ceilings")
        with self.assertRaisesRegex(
            GATE.GateError, "configured hook median ceilings changed"
        ):
            GATE.check(f.root)

    def test_retired_comparison_is_not_a_new_gate_requirement(self):
        f = self.fixture()

        def reference_faster(payload):
            payload["passed"] = False
            for run in payload["cases"]["write"]["runs"]["atm-core"]:
                run["interval_rates"] = [999999] * 10

        f.reports(bad=reference_faster)
        frozen = old_gate()
        with self.assertRaises(frozen.GateError):
            frozen.check(f.root)
        self.assertIn(f.measured, GATE.check(f.root))

    def test_same_campaign_uses_explicit_revision_not_filename(self):
        f = self.fixture()
        f.reports()
        path = next((f.root / "site/reports/benchmark/data/hook").glob("*.json"))
        report = json.loads(path.read_text())
        # Lexically earlier path must win by revision, then fail validation.
        report["revision"] = 4
        report["provenance"]["host"] = "wrong-host"
        f.write(
            "site/reports/benchmark/data/hook/000-correction.json", json.dumps(report)
        )
        f.commit("newer failed correction")
        with self.assertRaisesRegex(GATE.GateError, "wrong provenance"):
            GATE.check(f.root)

    def test_committed_provenance_capture_cannot_change(self):
        f = self.fixture()
        f.reports()
        path = f.root / "release/benchmark-provenance/rand-m5-20261208.json"
        value = json.loads(path.read_text())
        value["commands"]["hardware"]["stdout"] = "{}"
        path.write_text(json.dumps(value))
        f.commit("change named provenance capture")
        with self.assertRaisesRegex(
            GATE.GateError, "provenance capture changed after first commit"
        ):
            GATE.check(f.root)

    def test_unresolvable_source_blob_fails_closed(self):
        f = self.fixture()
        f.reports()
        path = next((f.root / "site/reports/benchmark/data/hook").glob("*.json"))
        report = json.loads(path.read_text())
        report["source"]["files"][0]["blob"] = "0" * 40
        report["revision"] = 4
        f.write(
            "site/reports/benchmark/data/hook/000-correction.json", json.dumps(report)
        )
        f.commit("bad history locator")
        with self.assertRaisesRegex(GATE.GateError, "blob or SHA256"):
            GATE.check(f.root)
