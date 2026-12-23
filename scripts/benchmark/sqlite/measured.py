#!/usr/bin/env python3
"""Measure the SQLite release floors on the controlled host."""

import argparse
import copy
import getpass
import json
import math
import platform
import statistics
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from thresholds import load_thresholds  # noqa: E402

CASES = ("write", "transaction")
REPETITIONS = 11


def rate(sample):
    for field in ("admitted", "errors", "rows_found", "completed"):
        if type(sample[field]) is not int or sample[field] < 0:
            raise ValueError(f"invalid {field}")
    if type(sample["interval_count"]) is not int or sample["interval_count"] < 10:
        raise ValueError("at least ten intervals required")
    rates = sample["interval_rates"]
    if len(rates) != sample["interval_count"] or any(
        not math.isfinite(x) or x < 0 for x in rates
    ):
        raise ValueError("invalid interval rates")
    if not math.isfinite(sample["seconds"]) or sample["seconds"] <= 0:
        raise ValueError("invalid duration")
    return statistics.median(rates)


def percentile(sorted_values, percent):
    index = (len(sorted_values) - 1) * percent / 100
    lower = math.floor(index)
    upper = math.ceil(index)
    return sorted_values[lower] + (sorted_values[upper] - sorted_values[lower]) * (
        index - lower
    )


def verdict(case, samples):
    if len(samples) != REPETITIONS:
        raise ValueError(f"{REPETITIONS} repetitions required")
    rates = [rate(sample) for sample in samples]
    intact = all(
        sample["errors"] == 0
        and sample["admitted"] == sample["rows_found"] == sample["completed"]
        for sample in samples
    )
    median = statistics.median(rates)
    ordered = sorted(rates)
    return {
        "passed": intact and median >= load_thresholds(ROOT)["sqlite"][case],
        "medians": {"sc-runtime": median},
        "run_count": len(samples),
        "errors": sum(sample["errors"] for sample in samples),
        "stats": {
            "sample_count": len(rates),
            "min": ordered[0],
            "p1": percentile(ordered, 1),
            "p10": percentile(ordered, 10),
            "median": median,
            "mean": statistics.mean(rates),
            "p90": percentile(ordered, 90),
            "p99": percentile(ordered, 99),
            "max": ordered[-1],
            "sigma": statistics.pstdev(rates),
        },
    }


class ArithmeticTests(unittest.TestCase):
    def test_verdict(self):
        sample = dict(
            admitted=2,
            errors=0,
            rows_found=2,
            completed=2,
            seconds=1.0,
            interval_count=10,
            interval_rates=[140_000.0] * 10,
        )
        samples = [copy.deepcopy(sample) for _ in range(REPETITIONS)]
        self.assertTrue(verdict("write", samples)["passed"])
        self.assertEqual(verdict("write", samples)["run_count"], REPETITIONS)
        self.assertEqual(verdict("write", samples)["stats"]["p99"], 140_000.0)
        with self.assertRaises(ValueError):
            verdict("write", samples[:-1])
        for field, value in (
            ("errors", 1),
            ("rows_found", 1),
            ("interval_rates", [139_999.0]),
        ):
            bad = copy.deepcopy(samples)
            for row in bad:
                row[field] = value * 10 if field == "interval_rates" else value
            self.assertFalse(verdict("write", bad)["passed"])
        self.assertTrue(verdict("transaction", samples)["passed"])
        for row in samples:
            row["interval_rates"] = [23_999.0] * 10
        self.assertFalse(verdict("transaction", samples)["passed"])
        with self.assertRaises(ValueError):
            rate({**sample, "interval_count": 9})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--toolchain", required=True)
    for name in ("runtime", "runtime-source", "output"):
        parser.add_argument("--" + name, required=True, type=Path)
    args = parser.parse_args()
    report = {
        "host": platform.node(),
        "controlled_host": platform.node().split(".")[0] == "rand-m5"
        and getpass.getuser() == "atmbench",
        "account": getpass.getuser(),
        "cases": {},
    }
    try:
        if not report["controlled_host"]:
            raise ValueError("campaign must run as atmbench on rand-m5")
        report["rustc"] = subprocess.check_output(
            ["rustup", "run", args.toolchain, "rustc", "--version", "--verbose"],
            text=True,
        ).strip()
        report["commits"] = {
            "sc-runtime": subprocess.check_output(
                ["git", "-C", str(args.runtime_source), "rev-parse", "HEAD"], text=True
            ).strip()
        }
        for case in CASES:
            samples = []
            for repetition in range(REPETITIONS):
                raw = subprocess.check_output(
                    [str(args.runtime), case, str(repetition)], text=True, timeout=1800
                )
                samples.append(json.loads(raw))
            report["cases"][case] = verdict(case, samples)
        report["passed"] = all(result["passed"] for result in report["cases"].values())
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        report.update(passed=False, error=str(error))
    args.output.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        unittest.main(argv=[sys.argv[0]])
    else:
        raise SystemExit(main())
