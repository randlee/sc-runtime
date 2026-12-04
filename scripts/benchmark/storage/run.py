#!/usr/bin/env python3
"""Run paired storage probes; timings are measurements, never unit-test oracles."""
import argparse
import copy
import json
import math
import platform
import statistics
import subprocess
import sys
import unittest
from pathlib import Path

CASES = ("write", "transaction")
SIDES = ("sc-runtime", "atm-core")


def rate(sample):
    for field in ("admitted", "errors", "rows_found", "completed"):
        if type(sample[field]) is not int or sample[field] < 0:
            raise ValueError(f"invalid {field}")
    if type(sample["interval_count"]) is not int or sample["interval_count"] < 10:
        raise ValueError("at least ten intervals required")
    rates = sample["interval_rates"]
    if not rates or any(not math.isfinite(x) or x < 0 for x in rates):
        raise ValueError("invalid interval rates")
    if not math.isfinite(sample["seconds"]) or sample["seconds"] <= 0:
        raise ValueError("invalid duration")
    # atm-core 08db61f4 scripts/smoke/benchmark_policy.py:79-85.
    return statistics.median(rates)


def verdict(case, samples):
    if any(len(samples[side]) != 6 for side in SIDES):
        raise ValueError("six repetitions required on both sides")
    rates = {side: [rate(x) for x in samples[side]] for side in SIDES}
    medians = {side: statistics.median(values) for side, values in rates.items()}
    intact = all(x["errors"] == 0 and x["admitted"] == x["rows_found"]
                 for side in SIDES for x in samples[side])
    passed = intact and medians[SIDES[0]] >= medians[SIDES[1]]
    passed &= case != "write" or medians[SIDES[0]] >= 46_000
    return {"passed": passed, "rates": rates, "medians": medians, "runs": samples}


class ArithmeticTests(unittest.TestCase):
    def test_verdict(self):
        sample = dict(admitted=2, errors=0, rows_found=2, completed=2,
                      seconds=1.0, interval_count=10, interval_rates=[46_000.0])
        samples = {side: [copy.deepcopy(sample) for _ in range(6)] for side in SIDES}
        self.assertTrue(verdict("write", samples)["passed"])
        for field, value in (("errors", 1), ("rows_found", 1),
                             ("interval_rates", [45_999.0])):
            bad = copy.deepcopy(samples)
            for row in bad[SIDES[0]]:
                row[field] = value
            self.assertFalse(verdict("write", bad)["passed"])
        bad = copy.deepcopy(samples)
        for row in bad[SIDES[1]]:
            row["interval_rates"] = [46_001.0]
        self.assertFalse(verdict("transaction", bad)["passed"])
        low = copy.deepcopy(samples)
        for side in SIDES:
            for row in low[side]:
                row["interval_rates"] = [1_000.0]
        self.assertTrue(verdict("transaction", low)["passed"])
        self.assertFalse(verdict("write", low)["passed"])
        with self.assertRaises(ValueError):
            verdict("write", {side: [] for side in SIDES})
        with self.assertRaises(ValueError):
            rate({**sample, "interval_count": 9})
        self.assertEqual(rate({**sample, "interval_rates": [2., 9., 4., 6.]}), 5.)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("runtime", "reference", "runtime-source", "reference-source", "output"):
        parser.add_argument("--" + name, required=True, type=Path)
    args = parser.parse_args()
    report = {"host": platform.node(), "controlled_host": False, "cases": {},
              "limitations": ["Owned reference backend omits LocalServiceRuntime forwarding.",
                              "Reference retains envelope/projection/FTS work.",
                              "Reference atomic operation includes a spawn_blocking hop.",
                              "Read-fanout and mixed-read cases omitted to fit the 450-line scope.",
                              "Transaction rates do not isolate Box allocation cost."]}
    try:
        report["commits"] = {side: subprocess.check_output(
            ["git", "-C", str(source), "rev-parse", "HEAD"], text=True).strip()
            for side, source in zip(SIDES, (args.runtime_source, args.reference_source))}
        for case in CASES:
            samples = {side: [] for side in SIDES}
            for repetition in range(6):
                for side in SIDES[::1 if repetition % 2 == 0 else -1]:
                    executable = args.runtime if side == SIDES[0] else args.reference
                    raw = subprocess.check_output([str(executable), case, str(repetition)], text=True, timeout=1800)
                    sample = json.loads(raw)
                    sample.update(side=side, case=case, repetition=repetition)
                    print(json.dumps(sample, allow_nan=False), flush=True)
                    samples[side].append(sample)
            report["cases"][case] = verdict(case, samples)
        report["passed"] = all(x["passed"] for x in report["cases"].values())
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        report.update(passed=False, error=str(error))
    args.output.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        unittest.main(argv=[sys.argv[0]])
    else:
        raise SystemExit(main())
