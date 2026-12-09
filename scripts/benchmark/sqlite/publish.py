#!/usr/bin/env python3
"""Publish a report and JSON twin from an already measured SQLite campaign."""

import argparse
import json
import re
import sys
import tempfile
from pathlib import Path
from evidence import load, render, validate

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from source_state import benchmark_tag, render_index  # noqa: E402

REPORTS = ROOT / "site/reports/benchmark-sqlite"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("campaign", type=Path, help="temporary measured campaign.json")
    args = parser.parse_args()
    path = args.campaign.resolve()
    allowed = (
        Path(tempfile.gettempdir()) / "sc-runtime-benchmarks/sqlite",
        ROOT / "docs/benchmarks/phase-h/sqlite-write-results",
    )
    if not any(path.is_relative_to(directory.resolve()) for directory in allowed):
        raise ValueError("campaign path is outside benchmark measurement locations")
    payload = load(path)
    payload["git_sha"] = payload["commits"]["sc-runtime"]
    payload["benchmark_tag"] = benchmark_tag(ROOT)
    payload["status"] = "PASS"
    payload["report_html"] = f"{path.parent.name}.html"
    if not (path.parent / "samples.jsonl").is_file():
        raise ValueError("raw samples.jsonl is required")
    # ADR-RUN-0015 point 4: a failed campaign is published too; the gate judges the newest.
    try:
        summary = validate(payload, payload["git_sha"])
    except ValueError as exc:
        payload["status"], payload["error"], summary = "FAIL", str(exc), {}
    name = path.parent.name
    if not re.fullmatch(r"\d{8}T\d{6}Z-rand-m5", name):
        raise ValueError("campaign directory must identify the controlled host")
    REPORTS.mkdir(parents=True, exist_ok=True)
    twin = REPORTS / f"{name}.campaign.json"
    report = {key: value for key, value in payload.items() if key != "cases"}
    report["cases"] = {}
    for case, values in payload.get("cases", {}).items():
        if not isinstance(values, dict):
            continue
        runs = values.get("runs", {})
        runtime_runs = runs.get("sc-runtime", [])
        report["cases"][case] = {
            "medians": values.get("medians", {}),
            "sample_count": {
                side: len(runs.get(side, [])) for side in ("sc-runtime", "atm-core")
            },
            "zero_errors": bool(runtime_runs)
            and all(row.get("errors") == 0 for row in runtime_runs),
            "equal_rows": bool(runtime_runs)
            and all(
                row.get("admitted") == row.get("completed") == row.get("rows_found")
                for row in runtime_runs
            ),
        }
    encoded = json.dumps(report, indent=2) + "\n"
    html_path = REPORTS / f"{name}.html"
    html = render(payload, summary)
    if twin.exists() or html_path.exists():
        if (
            not twin.is_file()
            or not html_path.is_file()
            or twin.read_text(encoding="utf-8") != encoded
            or html_path.read_text(encoding="utf-8") != html
        ):
            raise ValueError(f"refusing to overwrite existing evidence {twin}")
    else:
        twin.write_text(encoded, encoding="utf-8")
        html_path.write_text(html, encoding="utf-8")
    (REPORTS / "index.html").write_text(
        render_index(REPORTS, "SQLite benchmarks"), encoding="utf-8"
    )
    print(f"retained {twin.relative_to(ROOT)} and its HTML twin")


if __name__ == "__main__":
    main()
