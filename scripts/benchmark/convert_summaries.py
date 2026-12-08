#!/usr/bin/env python3
"""One-time conversion of tracked historical measurements; never runs a benchmark."""

import importlib.util
import json
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))


def module(name, relative):
    spec = importlib.util.spec_from_file_location(name, ROOT / relative)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


def historical_provenance():
    support = ROOT / "docs/benchmarks/phase-h/campaign-support"
    result = {}
    previous = support / "20261207T163253Z-rand-m5"
    if (previous / "measurement-state.json").is_file():
        state = json.loads((previous / "measurement-state.json").read_text())
        preflight = json.loads((previous / "preflight.json").read_text())
        for campaign in state["campaigns"]:
            result[campaign["kind"], "20261207"] = {
                "start_utc": campaign["start"],
                "end_utc": campaign["end"],
                "contention": state["host_context"],
                "reference_sha256": preflight["reference_sha256"],
            }
    recent = support / "20261208T073656Z-rand-m5"
    if (recent / "measurement-receipt.txt").is_file():
        values = dict(
            line.split("=", 1)
            for line in (recent / "measurement-receipt.txt").read_text().splitlines()
            if "=" in line
        )
        for kind in ("hook", "sqlite"):
            result[kind, "20261208"] = {
                "start_utc": values[kind + "_start"],
                "end_utc": values[kind + "_end"],
                "contention": "Team heavy jobs held; observed OS activity retained under lead disposition 01M9A99BHJXP7NJ6MZDN37SZPA. Post-launch syspolicyd about 9–14% CPU. No zero-load or continuous-monitoring claim.",
                "reference_sha256": module(
                    "sqlite_conversion_reference",
                    "scripts/benchmark/sqlite/evidence.py",
                ).REFERENCE_HASH,
            }
    return result


def convert():
    sqlite = module("sqlite_conversion", "scripts/benchmark/sqlite/evidence.py")
    hook = module("hook_conversion", "scripts/benchmark/hook/campaign.py")
    provenance = historical_provenance()
    for path in sorted(
        (ROOT / "site/reports/benchmark-sqlite").glob("*.campaign.json")
    ):
        raw = json.loads(path.read_text())
        name = path.name.removesuffix(".campaign.json")
        summary = sqlite.summarize(
            raw,
            campaign_id=name,
            benchmark_tag=raw.get("benchmark_tag"),
            provenance=provenance.get(("sqlite", name[:8]), {}),
        )
        # The historical producer and report must agree exactly before raw deletion.
        assert {
            k: {side: v["median"] for side, v in c["sides"].items()}
            for k, c in summary["cases"].items()
        } == {k: c["medians"] for k, c in raw["cases"].items()}
        path.with_name(name + ".summary.json").write_text(
            json.dumps(summary, indent=2) + "\n"
        )
        path.with_name(summary["report_html"]).write_text(sqlite.render(summary))
        path.unlink()
        path.with_name(raw["report_html"]).unlink()
    for path in sorted((ROOT / "site/reports/benchmark-hook").glob("*.campaign.json")):
        raw = json.loads(path.read_text())
        summary = hook.summarize(raw)
        summary.update(
            {
                k: v
                for k, v in provenance.get(("hook", raw["campaign_id"][:8]), {}).items()
                if k != "reference_sha256"
            }
        )
        for before, after in zip(raw["cases"], summary["cases"]):
            for state in ("cold", "warm"):
                for metric in ("median_ms", "p99_ms"):
                    assert before[state + "_" + metric] == after[state + "_" + metric]
        path.with_name(raw["campaign_id"] + ".summary.json").write_text(
            json.dumps(summary, indent=2) + "\n"
        )
        path.with_name(summary["report_html"]).write_text(
            hook.render_campaign_html(summary)
        )
        path.unlink()
        path.with_name(raw["report_html"]).unlink()
    phase_g = (
        ROOT / "docs/benchmarks/phase-g/sqlite-copy-results/20261206T001158Z-rand-m5"
    )
    if (phase_g / "campaign.json").exists():
        raw = json.loads((phase_g / "campaign.json").read_text())
        preflight = json.loads((phase_g / "preflight.json").read_text())
        end = json.loads((phase_g / "exit.json").read_text()).get("finished_utc")
        reference = next(
            (
                v
                for k, v in preflight["files"].items()
                if k.endswith("/reference-probe")
            ),
            None,
        )
        summary = sqlite.summarize(
            raw,
            campaign_id=phase_g.name,
            benchmark_tag=None,
            provenance={
                "start_utc": preflight.get("measurement_start_utc"),
                "end_utc": end,
                "reference_sha256": reference,
                "contention": "Historical phase-g limitations were recorded; branch/tag and any missing host-contention details are unavailable.",
            },
        )
        summary["report_html"] = "summary.html"
        (phase_g / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
        (phase_g / "summary.html").write_text(sqlite.render(summary))
        # Retain source assets used by the active runner and historical build procedure.
        for path in phase_g.iterdir():
            if path.name not in {
                "summary.json",
                "summary.html",
            } and not path.name.endswith((".rs.txt", ".py.txt")):
                path.unlink()
    if (phase_g / "summary.json").is_file():
        summary = json.loads((phase_g / "summary.json").read_text())
        summary["report_html"] = phase_g.name + ".summary.html"
        (
            ROOT / "site/reports/benchmark-sqlite" / (phase_g.name + ".summary.json")
        ).write_text(json.dumps(summary, indent=2) + "\n")
        (ROOT / "site/reports/benchmark-sqlite" / summary["report_html"]).write_text(
            sqlite.render(summary)
        )
    from reporting import render_monty

    monty_dir = ROOT / "site/reports/benchmark-monty"
    for path in sorted(monty_dir.glob("*.campaign.json")):
        raw = json.loads(path.read_text())
        summary = {
            k: raw.get(k)
            for k in (
                "campaign_id",
                "host",
                "git_sha",
                "rustc",
                "utc",
                "status",
                "cargo_profile",
                "sc_compose_cli_version",
            )
        }
        summary.update(
            {
                "schema": "sc-runtime/benchmark-monty-summary/v1",
                "source_branch": None,
                "benchmark_tag": raw.get("benchmark_tag"),
                "report_html": raw["campaign_id"] + ".summary.html",
            }
        )
        fields = (
            "id",
            "label",
            "strategy",
            "ms_per_run",
            "skipped",
            "skip_reason",
            "timed_iters",
            "total_ms",
            "max_ms_per_run",
            "status",
            "in_process_rss_bytes",
            "in_process_rss_note",
            "subprocess_rss_bytes",
            "subprocess_rss_note",
        )
        summary["cases"] = [{k: c[k] for k in fields if k in c} for c in raw["cases"]]
        page = render_monty(summary)
        path.with_name(raw["campaign_id"] + ".summary.json").write_text(
            json.dumps(summary, indent=2) + "\n"
        )
        path.with_name(summary["report_html"]).write_text(page)
        path.unlink()
        path.with_name(raw["report_html"]).unlink()
    from source_state import render_index

    (monty_dir / "index.html").write_text(
        render_index(monty_dir, "Historical Monty compose benchmarks")
    )
    raw_h = ROOT / "docs/benchmarks/phase-h/sqlite-write-results"
    if raw_h.exists():
        shutil.rmtree(raw_h)
    support = ROOT / "docs/benchmarks/phase-h/campaign-support"
    if support.exists():
        shutil.rmtree(support)
    for directory, title in (
        ("benchmark-hook", "Hook benchmarks"),
        ("benchmark-sqlite", "SQLite benchmarks"),
    ):
        report_dir = ROOT / "site/reports" / directory
        from source_state import render_index

        (report_dir / "index.html").write_text(render_index(report_dir, title))
    print("Converted existing values only; no benchmark, source-tag, or release write.")


if __name__ == "__main__":
    convert()
