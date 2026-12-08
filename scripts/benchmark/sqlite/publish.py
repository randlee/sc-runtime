#!/usr/bin/env python3
"""Publish compact values computed once from a host-local raw campaign."""

import argparse
import json
import re
import sys
from pathlib import Path

from evidence import SCHEMA, load, render, summarize

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from source_state import benchmark_tag, render_index

REPORTS = ROOT / "site/reports/benchmark-sqlite"


def publish(payload: dict, reports: Path = REPORTS) -> None:
    name = payload["campaign_id"]
    if not re.fullmatch(r"\d{8}T\d{6}Z-rand-m5", name):
        raise ValueError("campaign directory must identify the controlled host")
    reports.mkdir(parents=True, exist_ok=True)
    twin = reports / (name + ".summary.json")
    page = reports / payload["report_html"]
    encoded, html = json.dumps(payload, indent=2) + "\n", render(payload)
    if twin.exists() or page.exists():
        if (
            not twin.is_file()
            or not page.is_file()
            or twin.read_text() != encoded
            or page.read_text() != html
        ):
            raise ValueError(f"refusing to overwrite existing summary {twin}")
    else:
        twin.write_text(encoded, encoding="utf-8")
        page.write_text(html, encoding="utf-8")
    (reports / "index.html").write_text(
        render_index(reports, "SQLite benchmarks"), encoding="utf-8"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "campaign", type=Path, help="host-local raw campaign, outside Git"
    )
    args = parser.parse_args()
    path = args.campaign.resolve()
    if path.is_relative_to(ROOT.resolve()):
        raise ValueError("raw campaign input must remain outside the repository")
    raw = load(path)
    provenance_path = path.with_name("provenance.json")
    provenance = load(provenance_path) if provenance_path.is_file() else {}
    try:
        payload = summarize(
            raw,
            campaign_id=path.parent.name,
            benchmark_tag=benchmark_tag(ROOT),
            provenance=provenance,
        )
    except (ValueError, KeyError, TypeError) as exc:
        payload = {
            "schema": SCHEMA,
            "campaign_id": path.parent.name,
            "git_sha": raw.get("commits", {}).get("sc-runtime"),
            "benchmark_tag": benchmark_tag(ROOT),
            "source_branch": provenance.get("source_branch"),
            "host": raw.get("host"),
            "account": raw.get("account"),
            "controlled_host": raw.get("controlled_host"),
            "cargo_profile": "release",
            "rustc": raw.get("rustc"),
            "reference_commit": raw.get("commits", {}).get("atm-core"),
            "reference_sha256": provenance.get("reference_sha256"),
            "start_utc": provenance.get("start_utc"),
            "end_utc": provenance.get("end_utc"),
            "contention": provenance.get("contention"),
            "status": "FAIL",
            "passed": False,
            "producer_passed": False,
            "sample_count": None,
            "error_count": None,
            "cases": {},
            "error": str(exc),
            "report_html": path.parent.name + ".summary.html",
        }
    publish(payload)
    print("retained compact SQLite summary and HTML only; raw data remains host-local")


if __name__ == "__main__":
    main()
