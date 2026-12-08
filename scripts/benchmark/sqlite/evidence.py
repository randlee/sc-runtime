"""Produce compact SQLite values once; validate consistency without retained raw data."""

from __future__ import annotations

import json
import math
import statistics
from pathlib import Path

REFERENCE = "08db61f4f4e5057b1f6b77301a9a6766b2224a1d"
REFERENCE_HASH = "6c98846450ce09dbe0c00d3d572fc7e8870216d5684cd822861e2407e7c716c9"
SCHEMA = "sc-runtime/benchmark-sqlite-summary/v1"
SIDES = ("sc-runtime", "atm-core")
FLOORS = {"write": 140_000, "transaction": 24_000}


def distribution(values: list[float]) -> dict:
    if not values or any(
        type(n) not in (int, float) or not math.isfinite(n) or n < 0 for n in values
    ):
        raise ValueError("invalid SQLite rates")
    ordered = sorted(values)
    return {
        "median": statistics.median(ordered),
        "p50": statistics.median(ordered),
        "p90": ordered[math.ceil(len(ordered) * 0.90) - 1],
        "p99": ordered[math.ceil(len(ordered) * 0.99) - 1],
        "min": ordered[0],
        "max": ordered[-1],
    }


def summarize(
    raw: dict,
    *,
    campaign_id: str,
    benchmark_tag: str | None,
    provenance: dict | None = None,
) -> dict:
    """Compute values from samples at production/conversion time, then discard arrays."""
    cases = {}
    for case, floor in FLOORS.items():
        sides = {}
        for side in SIDES:
            samples = raw["cases"][case]["runs"][side]
            if sorted(s.get("repetition", -1) for s in samples) != list(range(10)):
                raise ValueError("SQLite repetitions must be unique and complete")
            for sample in samples:
                repetition = sample["repetition"]
                expected = 2 * repetition + (
                    int(side == "atm-core")
                    if repetition % 2 == 0
                    else int(side == "sc-runtime")
                )
                if (
                    sample.get("case") != case
                    or sample.get("side") != side
                    or sample.get("execution_index") != expected
                ):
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
                intervals = sample["interval_rates"]
                if (
                    type(sample.get("interval_count")) is not int
                    or sample["interval_count"] < 10
                    or len(intervals) != sample["interval_count"]
                ):
                    raise ValueError("invalid SQLite interval count")
                distribution(intervals)
            values = [statistics.median(sample["interval_rates"]) for sample in samples]
            sides[side] = {
                **distribution(values),
                "sample_count": len(samples),
                "error_count": sum(sample["errors"] for sample in samples),
                "row_accounting_equal": all(
                    type(sample["admitted"]) is int
                    and sample["admitted"] > 0
                    and sample["admitted"]
                    == sample["completed"]
                    == sample["rows_found"]
                    for sample in samples
                ),
            }
        floor_pass = sides["sc-runtime"]["median"] >= floor
        reference_pass = sides["sc-runtime"]["median"] >= sides["atm-core"]["median"]
        cases[case] = {
            "sides": sides,
            "floor": floor,
            "passes_floor": floor_pass,
            "passes_reference": reference_pass,
            "passed": floor_pass
            and reference_pass
            and all(
                s["sample_count"] == 10
                and s["error_count"] == 0
                and s["row_accounting_equal"]
                for s in sides.values()
            ),
        }
    producer_passed = (
        raw.get("passed") is True and (provenance or {}).get("runner_exit", 0) == 0
    )
    passed = producer_passed and all(c["passed"] for c in cases.values())
    return {
        "schema": SCHEMA,
        "campaign_id": campaign_id,
        "git_sha": raw["commits"]["sc-runtime"],
        "source_branch": None,
        "benchmark_tag": benchmark_tag,
        "host": raw.get("host"),
        "account": raw.get("account"),
        "controlled_host": raw.get("controlled_host"),
        "rustc": str(raw.get("rustc") or "").split("\n")[0],
        "cargo_profile": "release",
        "reference_commit": raw["commits"]["atm-core"],
        "reference_sha256": None,
        "start_utc": None,
        "end_utc": None,
        "contention": "Unavailable in retained provenance.",
        **{
            k: v
            for k, v in (provenance or {}).items()
            if k
            in {
                "source_branch",
                "reference_sha256",
                "start_utc",
                "end_utc",
                "contention",
            }
        },
        "producer_passed": producer_passed,
        "error": "Benchmark producer reported failure."
        if not producer_passed
        else None,
        "cases": cases,
        "sample_count": sum(
            s["sample_count"] for c in cases.values() for s in c["sides"].values()
        ),
        "error_count": sum(
            s["error_count"] for c in cases.values() for s in c["sides"].values()
        ),
        "passed": passed,
        "status": "PASS" if passed else "FAIL",
        "report_html": campaign_id + ".summary.html",
    }


def validate(payload: dict, source: str) -> dict[str, dict[str, float]]:
    """Check summary values/flags/provenance; this cannot recompute absent raw samples."""
    from source_state import require_summary_values

    require_summary_values(payload)
    if payload.get("schema") != SCHEMA:
        raise ValueError("SQLite summary is missing or has the wrong schema")
    if payload.get("git_sha") != source:
        raise ValueError("SQLite campaign has wrong measured source")
    if (
        payload.get("reference_commit") != REFERENCE
        or payload.get("reference_sha256") != REFERENCE_HASH
    ):
        raise ValueError("SQLite campaign has wrong reference source or qualified hash")
    if (
        str(payload.get("host", "")).split(".")[0] != "rand-m5"
        or payload.get("account") != "atmbench"
        or payload.get("controlled_host") is not True
    ):
        raise ValueError("SQLite campaign was not run on the controlled host")
    if (
        not str(payload.get("rustc", "")).startswith("rustc 1.98.1 ")
        or payload.get("cargo_profile") != "release"
    ):
        raise ValueError("SQLite summary has wrong toolchain or profile")
    if (
        payload.get("sample_count") != 40
        or type(payload.get("sample_count")) is not int
    ):
        raise ValueError("SQLite campaign requires forty samples")
    if payload.get("error_count") != 0 or type(payload.get("error_count")) is not int:
        raise ValueError("SQLite campaign has nonzero errors")
    if set(payload.get("cases", {})) != set(FLOORS):
        raise ValueError("SQLite summary requires write and transaction cases")
    result = {}
    for case, floor in FLOORS.items():
        row = payload["cases"][case]
        if set(row.get("sides", {})) != set(SIDES) or row.get("floor") != floor:
            raise ValueError("SQLite summary has wrong sides or floor")
        for side in SIDES:
            s = row["sides"][side]
            if type(s.get("sample_count")) is not int or s["sample_count"] != 10:
                raise ValueError(
                    "SQLite campaign requires ten samples per side and case"
                )
            if (
                type(s.get("error_count")) is not int
                or s["error_count"] != 0
                or s.get("row_accounting_equal") is not True
            ):
                raise ValueError("SQLite errors or row accounting mismatch")
            values = [s.get(k) for k in ("min", "median", "p50", "p90", "p99", "max")]
            if any(
                type(v) not in (int, float) or not math.isfinite(v) or v < 0
                for v in values
            ):
                raise ValueError("invalid SQLite summary rates")
            if not (
                s["min"] <= s["median"] == s["p50"] <= s["p90"] <= s["p99"] <= s["max"]
            ):
                raise ValueError("inconsistent SQLite percentiles")
        medians = {side: row["sides"][side]["median"] for side in SIDES}
        floor_pass = medians["sc-runtime"] >= floor
        reference_pass = medians["sc-runtime"] >= medians["atm-core"]
        if (
            row.get("passes_floor") is not floor_pass
            or row.get("passes_reference") is not reference_pass
            or row.get("passed") is not (floor_pass and reference_pass)
        ):
            raise ValueError("SQLite pass flags disagree with summary values")
        if not reference_pass:
            raise ValueError(f"SQLite {case} rate below reference median")
        if not floor_pass:
            raise ValueError(f"SQLite {case} rate below {floor}")
        result[case] = medians
    if (
        payload.get("producer_passed") is not True
        or payload.get("passed") is not True
        or payload.get("status") != "PASS"
    ):
        raise ValueError("SQLite campaign did not pass")
    return result


def render(payload: dict, summary: dict | None = None) -> str:
    from reporting import provenance
    from reporting import render as render_report

    rows = [
        {
            "case_id": f"{case} / {side}",
            "description": f"Median/p50 {v['median']:,.2f}; p90 {v['p90']:,.2f}; p99 {v['p99']:,.2f}; min {v['min']:,.2f}; max {v['max']:,.2f} rows/s. Samples {v['sample_count']}; errors {v['error_count']}; row counts equal: {v['row_accounting_equal']}.",
            "outcome": "PASS" if row["passed"] else "FAIL",
        }
        for case, row in payload["cases"].items()
        for side, v in row["sides"].items()
    ]
    return render_report(
        "SQLite paired benchmark",
        payload["status"],
        rows,
        provenance(payload),
        samples=payload["sample_count"],
        errors=payload["error_count"],
        description="Write median floor 140,000 rows/s; transaction median floor 24,000 rows/s; both at least the reference median.",
        templates=Path(__file__).resolve().parents[1] / "templates",
        summary=payload,
    )


def load(path: Path) -> dict:
    result = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(result, dict):
        raise ValueError("SQLite summary must be a JSON object")
    return result
