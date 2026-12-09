"""Validate and render the existing paired SQLite benchmark results."""

from __future__ import annotations

import html
import json
import math
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from thresholds import load_thresholds  # noqa: E402

ROOT = Path(__file__).resolve().parents[3]
REFERENCE = "08db61f4f4e5057b1f6b77301a9a6766b2224a1d"
SIDES = ("sc-runtime", "atm-core")


def validate(payload: dict, source: str) -> dict[str, dict[str, float]]:
    if (
        payload.get("git_sha") != source
        or payload.get("commits", {}).get("sc-runtime") != source
    ):
        raise ValueError("SQLite campaign has wrong measured source")
    if payload.get("commits", {}).get("atm-core") != REFERENCE:
        raise ValueError("SQLite campaign has wrong reference source")
    if (
        payload.get("host", "").split(".")[0] != "rand-m5"
        or payload.get("account") != "atmbench"
        or payload.get("controlled_host") is not True
    ):
        raise ValueError("SQLite campaign was not run on the controlled host")
    if payload.get("passed") is not True:
        raise ValueError("SQLite campaign did not pass")
    summary = {}
    for case in ("write", "transaction"):
        runs = payload["cases"][case]["runs"]
        medians = {}
        for side in SIDES:
            samples = runs[side]
            if not isinstance(samples, list) or len(samples) not in (10, 11):
                raise ValueError(
                    "SQLite campaign requires ten or eleven samples per side and case"
                )
            if sorted(sample.get("repetition") for sample in samples) != list(
                range(len(samples))
            ):
                raise ValueError("SQLite repetitions must be unique and complete")
            rates = []
            for sample in samples:
                if sample.get("case") != case or sample.get("side") != side:
                    raise ValueError("SQLite sample case or side mismatch")
                repetition = sample["repetition"]
                expected = 2 * repetition + (
                    int(side == "atm-core")
                    if repetition % 2 == 0
                    else int(side == "sc-runtime")
                )
                if sample.get("execution_index") != expected:
                    raise ValueError(
                        "SQLite sample order is not paired and alternating"
                    )
                seconds = sample.get("seconds")
                if (
                    type(seconds) not in (int, float)
                    or not math.isfinite(seconds)
                    or seconds < 20
                ):
                    raise ValueError("SQLite sample duration is less than 20 seconds")
                values = [
                    sample[k] for k in ("admitted", "completed", "rows_found", "errors")
                ]
                if any(type(v) is not int or v < 0 for v in values) or (
                    side == "sc-runtime"
                    and (values[0] == 0 or values[3] != 0 or len(set(values[:3])) != 1)
                ):
                    raise ValueError("SQLite errors or row accounting mismatch")
                intervals = sample["interval_rates"]
                if (
                    type(sample["interval_count"]) is not int
                    or sample["interval_count"] < 10
                    or len(intervals) != sample["interval_count"]
                    or any(
                        type(n) not in (int, float) or not math.isfinite(n) or n < 0
                        for n in intervals
                    )
                ):
                    raise ValueError("invalid SQLite interval rates")
                rates.append(statistics.median(intervals))
            medians[side] = statistics.median(rates)
            reported_rates = payload["cases"][case]["rates"][side]
            reported_median = payload["cases"][case]["medians"][side]
            if (
                len(reported_rates) != len(rates)
                or any(
                    not math.isclose(a, b, rel_tol=1e-9)
                    for a, b in zip(reported_rates, rates)
                )
                or not math.isclose(reported_median, medians[side], rel_tol=1e-9)
            ):
                raise ValueError("SQLite reported rates do not match measurements")
        floor = load_thresholds(ROOT)["sqlite"][case]
        if medians["sc-runtime"] < floor:
            raise ValueError(f"SQLite {case} rate below {floor}")
        summary[case] = medians
    return summary


def validate_report(payload: dict, source: str) -> dict[str, dict[str, float]]:
    """Check the retained summary without requiring per-call measurements."""
    if (
        payload.get("git_sha") != source
        or payload.get("commits", {}).get("sc-runtime") != source
    ):
        raise ValueError("SQLite report has wrong measured source")
    if payload.get("commits", {}).get("atm-core") != REFERENCE:
        raise ValueError("SQLite report has wrong reference source")
    if (
        payload.get("host", "").split(".")[0] != "rand-m5"
        or payload.get("account") != "atmbench"
        or payload.get("controlled_host") is not True
        or payload.get("passed") is not True
        or payload.get("status") != "PASS"
    ):
        raise ValueError("SQLite report did not pass with controlled-host provenance")
    result = {}
    for case, floor in load_thresholds(ROOT)["sqlite"].items():
        data = payload.get("cases", {}).get(case, {})
        medians = data.get("medians", {})
        counts = data.get("sample_count", {})
        if (
            counts != {"sc-runtime": 11, "atm-core": 11}
            or data.get("zero_errors") is not True
            or data.get("equal_rows") is not True
        ):
            raise ValueError(f"SQLite {case} lacks eleven valid paired runs")
        for side in SIDES:
            value = medians.get(side)
            if (
                type(value) not in (int, float)
                or not math.isfinite(value)
                or value <= 0
            ):
                raise ValueError(f"invalid SQLite {case} {side} median")
        if medians["sc-runtime"] < floor:
            raise ValueError(f"SQLite {case} rate below {floor}")
        result[case] = medians
    return result


def render(payload: dict, summary: dict) -> str:
    floors = load_thresholds(ROOT)["sqlite"]
    rows = "".join(
        f"<tr><td>{case}</td><td>{values['sc-runtime']:.2f}</td><td>{values['atm-core']:.2f}</td></tr>"
        for case, values in summary.items()
    )
    return (
        '<!doctype html>\n<html lang="en"><meta charset="utf-8"><title>SQLite benchmark</title>'
        f"<h1>SQLite paired benchmark</h1><p>Source: {html.escape(payload['git_sha'])}; tag: {html.escape(payload['benchmark_tag'])}. "
        + (
            f"<strong>FAIL</strong>: {html.escape(payload['error'])}. "
            if payload.get("status") == "FAIL"
            else "Eleven processes per side and case; zero errors and admitted = completed = persisted. "
        )
        + (
            f"Write median floor: {floors['write']:,} rows/s; transaction median floor: {floors['transaction']:,} rows/s.</p>"
            if any(
                payload.get("cases", {})
                .get(case, {})
                .get("sample_count", {})
                .get("sc-runtime")
                == 11
                or len(
                    payload.get("cases", {})
                    .get(case, {})
                    .get("runs", {})
                    .get("sc-runtime", [])
                )
                == 11
                for case in ("write", "transaction")
            )
            else "Write median floor: 140,000 rows/s; transaction median floor: 24,000 rows/s; both at least the reference median.</p>"
        )
        + "<table><tr><th>Case</th><th>sc-runtime rows/s</th><th>atm-core rows/s</th></tr>"
        + rows
        + "</table></html>\n"
    )


def load(path: Path) -> dict:
    result = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(result, dict):
        raise ValueError("SQLite campaign must be a JSON object")
    return result
