"""Deterministic producer and public-report checks; fixture data is not live proof."""

import copy
import importlib.util
import json
import sys
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))


def module(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


SQLITE = module("summary_sqlite", "scripts/benchmark/sqlite/evidence.py")
HOOK = module("summary_hook", "scripts/benchmark/hook/campaign.py")


def fixture():
    cases = {}
    for case, floor in SQLITE.FLOORS.items():
        sides = {}
        for side in SQLITE.SIDES:
            rate = floor - (1000 if side == "atm-core" else 0)
            sides[side] = [
                dict(
                    case=case,
                    side=side,
                    repetition=i,
                    execution_index=2 * i
                    + (
                        int(side == "atm-core")
                        if i % 2 == 0
                        else int(side == "sc-runtime")
                    ),
                    admitted=100,
                    completed=100,
                    rows_found=100,
                    errors=0,
                    seconds=20,
                    interval_count=10,
                    interval_rates=[rate] * 10,
                )
                for i in range(10)
            ]
        cases[case] = {"runs": sides}
    return dict(
        commits={"sc-runtime": "a" * 40, "atm-core": SQLITE.REFERENCE},
        host="rand-m5",
        account="atmbench",
        controlled_host=True,
        rustc="rustc 1.98.1 fixture",
        passed=True,
        cases=cases,
    )


class SummaryProducerTests(unittest.TestCase):
    def test_process_medians_have_equal_weight_and_raw_is_discarded(self):
        raw = fixture()
        rows = raw["cases"]["write"]["runs"]["sc-runtime"]
        for i, row in enumerate(rows):
            row["interval_rates"] = [140000 + i * 1000] * 10
        rows[-1].update(interval_rates=[999999] * 1000, interval_count=1000)
        result = SQLITE.summarize(
            raw,
            campaign_id="fixture",
            benchmark_tag="benchmark-v0.5.0",
            provenance={
                "reference_sha256": SQLITE.REFERENCE_HASH,
                "source_branch": "recorded-branch",
                "packages": ["must not leak"],
            },
        )
        values = result["cases"]["write"]["sides"]["sc-runtime"]
        self.assertEqual(
            (
                values["median"],
                values["p50"],
                values["p90"],
                values["p99"],
                values["min"],
                values["max"],
            ),
            (144500, 144500, 148000, 999999, 140000, 999999),
        )
        self.assertEqual(result["sample_count"], 40)
        self.assertEqual(result["error_count"], 0)
        self.assertEqual(result["source_branch"], "recorded-branch")
        encoded = json.dumps(result)
        for name in ("interval_rates", '"runs"', '"rates"', '"packages"'):
            self.assertNotIn(name, encoded)
        self.assertEqual(
            SQLITE.validate(result, "a" * 40)["write"]["sc-runtime"], 144500
        )

    def test_nonzero_runner_exit_is_not_a_success(self):
        result = SQLITE.summarize(
            fixture(),
            campaign_id="fixture",
            benchmark_tag=None,
            provenance={"reference_sha256": SQLITE.REFERENCE_HASH, "runner_exit": 7},
        )
        self.assertFalse(result["passed"])
        self.assertEqual(result["status"], "FAIL")
        with self.assertRaisesRegex(ValueError, "did not pass"):
            SQLITE.validate(result, "a" * 40)

    def test_producer_refuses_broken_sample_structure(self):
        for mutation in (
            lambda s: s.update(execution_index=99),
            lambda s: s.update(seconds=19),
            lambda s: s.update(interval_count=9),
        ):
            raw = fixture()
            mutation(raw["cases"]["write"]["runs"]["sc-runtime"][0])
            with self.assertRaises(ValueError):
                SQLITE.summarize(raw, campaign_id="fixture", benchmark_tag=None)

    def test_errors_and_accounting_produce_failed_values(self):
        for mutation in (
            lambda s: s.update(errors=1),
            lambda s: s.update(rows_found=99),
        ):
            raw = fixture()
            mutation(raw["cases"]["write"]["runs"]["sc-runtime"][0])
            result = SQLITE.summarize(raw, campaign_id="fixture", benchmark_tag=None)
            self.assertFalse(result["passed"])
            self.assertEqual(result["status"], "FAIL")

    def test_hook_summaries_preserve_percentiles_and_output_result(self):
        raw = {
            "campaign_id": "fixture",
            "status": "MEASURED",
            "cases": [
                dict(
                    kind=k,
                    input={"n": 41},
                    output=[{"n": 42}],
                    cold_ns=list(range(1, 51)),
                    warm_ns=[2] * 50,
                )
                for k in ("monty", "python", "process")
            ],
        }
        result = HOOK.summarize(raw)
        HOOK.validate_gate(result)
        self.assertEqual(result["cases"][0]["cold_median_ms"], 25.5 / 1_000_000)
        self.assertEqual(result["cases"][0]["cold_p99_ms"], 50 / 1_000_000)
        self.assertNotIn("_ns", json.dumps(result))
        bad = copy.deepcopy(result)
        bad["cases"][0]["output_matches"] = False
        with self.assertRaises(HOOK.CampaignError):
            HOOK.validate_gate(bad)

    def test_retained_release_values_are_full_precision(self):
        result = json.loads(
            (
                ROOT
                / "site/reports/benchmark-sqlite/20261208T073701Z-rand-m5.summary.json"
            ).read_text()
        )
        values = SQLITE.validate(result, "69320c25bc91a3e090450ec67cb6ab4b32ed42f5")
        self.assertEqual(
            values,
            {
                "write": {
                    "sc-runtime": 159949.10615251242,
                    "atm-core": 44936.58761481897,
                },
                "transaction": {
                    "sc-runtime": 25594.73773272268,
                    "atm-core": 20570.413840806847,
                },
            },
        )
        self.assertEqual(result["sample_count"], 40)

    def test_actual_compose_xhtml_pattern_escapes_values(self):
        from reporting import render

        page = render(
            "Summary <&>",
            "VALUES",
            [{"case_id": "row", "description": "Values <&>", "outcome": "MEASURED"}],
            {"Source commit": "a" * 40},
        )
        self.assertIn("Values &lt;&amp;&gt;", page)
        start = page.index('<section xmlns="http://www.w3.org/1999/xhtml"')
        fragment = page[start : page.index("<footer", start)].strip()
        ET.fromstring(fragment)
        self.assertIn("Source commit: " + "a" * 40, fragment)


if __name__ == "__main__":
    unittest.main()
