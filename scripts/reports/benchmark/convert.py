#!/usr/bin/env python3
"""One-time qualified conversion from immutable campaign blobs to report data."""

from __future__ import annotations
import argparse
import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[3]
VERSION = "2"
CONFIG = "release/benchmark-report.toml"
DATA_ROOT = "site/reports/benchmark/data"


def git(root, *args):
    return subprocess.check_output(["git", *args], cwd=root)


def stats(values):
    values = sorted(values)
    if not values or any(
        type(v) not in (int, float) or not math.isfinite(v) for v in values
    ):
        raise ValueError("statistics require finite numeric values")
    return dict(
        count=len(values),
        min=min(values),
        p01=values[math.ceil(len(values) * 0.01) - 1],
        median=statistics.median(values),
        mean=statistics.mean(values),
        sigma=statistics.pstdev(values),
        p99=values[math.ceil(len(values) * 0.99) - 1],
        max=max(values),
    )


def source(root, commit, path):
    raw = git(root, "show", f"{commit}:{path}")
    return dict(
        commit=commit,
        path=path,
        blob=git(root, "rev-parse", f"{commit}:{path}").decode().strip(),
        sha256=hashlib.sha256(raw).hexdigest(),
    )


def convert(payload, benchmark, campaign_id, config):
    stamp = campaign_id.split("-")[0]
    utc = (
        payload.get("utc")
        or f"{stamp[:4]}-{stamp[4:6]}-{stamp[6:8]}T{stamp[9:11]}:{stamp[11:13]}:{stamp[13:15]}Z"
    )
    result = dict(
        schema="sc-bench-report/2",
        revision=2,
        release=payload.get("benchmark_tag") or "unavailable",
        provenance=dict(
            repo=config["repo"],
            benchmark=benchmark,
            campaign_id=campaign_id,
            utc=utc,
            host=payload.get("host", "unavailable"),
            account=payload.get("account", "unavailable"),
            controlled_host=payload.get("controlled_host"),
            measured_commit=payload.get("git_sha")
            or payload.get("commits", {}).get("sc-runtime"),
            benchmark_tag=payload.get("benchmark_tag"),
            toolchain=payload.get("rustc", "unavailable"),
            profile=payload.get("cargo_profile", "unavailable"),
            harness=payload.get("harness", "unavailable"),
            branch=payload.get("branch", "unavailable"),
            machine={
                k: payload.get("machine", {}).get(k, "unavailable")
                for k in ("model", "cpu", "cores", "memory", "os")
            },
        ),
        description=config[benchmark]["description"],
        metrics=[],
        recorded_passed=payload.get("passed"),
        verdict="MEASURED",
        rule="Descriptive measurement; no threshold",
    )
    if benchmark == "sqlite":
        result["provenance"].update(
            profile="release", harness=config["sqlite"]["harness"]
        )
        for case, data in payload["cases"].items():
            runs = []
            for sample in data["runs"]["sc-runtime"]:
                interval = stats(sample["interval_rates"])
                run = {
                    k: sample[k]
                    for k in (
                        "repetition",
                        "execution_index",
                        "seconds",
                        "admitted",
                        "completed",
                        "rows_found",
                        "errors",
                        "interval_count",
                    )
                }
                run.update(value=interval["median"], interval_stats=interval)
                for key in (
                    "observed_journal_mode",
                    "synchronous",
                    "source_cited_per_connection_settings",
                    "transactions",
                    "rate_unit",
                ):
                    if key in sample:
                        run[key] = sample[key]
                runs.append(run)
            aggregate = stats([r["value"] for r in runs])
            floor = config["sqlite"]["floors"][case]
            passed = aggregate["median"] >= floor and all(
                r["errors"] == 0 and r["admitted"] == r["completed"] == r["rows_found"]
                for r in runs
            )
            result["metrics"].append(
                dict(
                    id=case,
                    unit="row writes/s",
                    direction="higher",
                    floor=floor,
                    rule="runtime median >= floor; zero errors; equal row accounting",
                    verdict="PASS" if passed else "FAIL",
                    sides={"sc-runtime": dict(runs=runs, aggregates=aggregate)},
                )
            )
        result["verdict"] = (
            "PASS" if all(m["verdict"] == "PASS" for m in result["metrics"]) else "FAIL"
        )
        result["rule"] = (
            "Current throughput floors, zero errors and equal row accounting"
        )
    elif benchmark == "hook":
        for case in payload["cases"]:
            for state in ("cold", "warm"):
                samples = case[state + "_ns"]
                aggregate = stats([v / 1_000_000 for v in samples])
                aggregate["median"] = statistics.median(samples) / 1_000_000
                aggregate["p99"] = (
                    sorted(samples)[math.ceil(len(samples) * 0.99) - 1] / 1_000_000
                )
                result["metrics"].append(
                    dict(
                        id=case["kind"] + "-" + state,
                        unit="ms",
                        direction="lower",
                        floor=None,
                        rule="No latency threshold",
                        verdict="MEASURED",
                        input=case["input"],
                        output=case["output"],
                        sides={
                            case["kind"]: dict(
                                samples=samples,
                                sample_unit="ns",
                                runs=[],
                                aggregates=aggregate,
                            )
                        },
                    )
                )
    else:
        for case in payload.get("cases", []):
            if case.get("ms_per_run") is None:
                continue
            result["metrics"].append(
                dict(
                    id=case["id"],
                    unit="ms",
                    direction="lower",
                    floor=None,
                    rule="Historical mean from original campaign; distribution unavailable",
                    verdict=case.get("status", "MEASURED"),
                    sides={
                        case.get("label", case["id"]): dict(
                            runs=[],
                            aggregates=dict(
                                count=case.get("timed_iters"),
                                mean=case["ms_per_run"],
                                median=None,
                                p99=None,
                                sigma=None,
                                min=None,
                                max=case.get("max_ms_per_run"),
                            ),
                        )
                    },
                )
            )
        for case in payload.get("cases", []):
            for field, unit in (
                ("in_process_rss_bytes", "bytes"),
                ("subprocess_rss_bytes", "bytes"),
                ("total_ms", "ms"),
            ):
                value = case.get(field)
                if value is None:
                    continue
                result["metrics"].append(
                    dict(
                        id=case["id"] + "-" + field,
                        unit=unit,
                        direction="lower",
                        floor=None,
                        rule="Original campaign observation: " + field,
                        verdict=case.get("status", "MEASURED"),
                        measurement="observed",
                        sides={
                            case.get("label", case["id"]): dict(
                                runs=[],
                                aggregates=dict(
                                    count=1,
                                    mean=value,
                                    median=None,
                                    p99=None,
                                    sigma=None,
                                    min=None,
                                    max=None,
                                ),
                            )
                        },
                    )
                )
    return result


def convert_one(root, path, benchmark, config):
    commit = config["source_commit"]
    raw = json.loads(git(root, "show", f"{commit}:{path}"))
    campaign_id = raw.get("campaign_id") or (
        Path(path).parent.name
        if Path(path).name == "campaign.json"
        else Path(path).name.removesuffix(".campaign.json")
    )
    result = convert(raw, benchmark, campaign_id, config)
    paths = [path]
    if raw.get("raw_campaign"):
        paths += [raw["raw_campaign"], raw["raw_samples"]]
        original = json.loads(git(root, "show", f"{commit}:{raw['raw_campaign']}"))
        excluded = {
            "git_sha",
            "raw_campaign",
            "raw_samples",
            "status",
            "report_html",
            "benchmark_tag",
            "error",
        }
        if original != {k: v for k, v in raw.items() if k not in excluded}:
            raise ValueError("SQLite report differs from raw campaign")
        rows = [
            json.loads(line)
            for line in git(root, "show", f"{commit}:{raw['raw_samples']}").splitlines()
        ]
        recorded = [
            r
            for c in original["cases"].values()
            for side in c["runs"].values()
            for r in side
        ]
        key = lambda r: (r["case"], r["side"], r["repetition"])
        if sorted(rows, key=key) != sorted(recorded, key=key):
            raise ValueError("SQLite raw samples differ from campaign")
    result["source"] = dict(
        files=[source(root, commit, p) for p in paths],
        converter="scripts/reports/benchmark/convert.py",
        version=VERSION,
    )
    return result


def conversions(root, config):
    reports = []
    files = (
        git(root, "ls-tree", "-r", "--name-only", config["source_commit"])
        .decode()
        .splitlines()
    )
    for path in files:
        benchmark = next(
            (
                b
                for b in ("hook", "sqlite", "monty")
                if path.startswith(f"site/reports/benchmark-{b}/")
                and path.endswith(".campaign.json")
            ),
            None,
        )
        if path.startswith(
            "docs/benchmarks/phase-g/sqlite-copy-results/"
        ) and path.endswith("/campaign.json"):
            benchmark = "sqlite"
        if benchmark:
            reports.append(convert_one(root, path, benchmark, config))
    return annotate(reports)


def annotate(reports):
    reports.sort(key=lambda r: (r["provenance"]["utc"], r["provenance"]["campaign_id"]))
    history = {}
    seen = set()
    for report in reports:
        unique = (
            report["provenance"]["benchmark"],
            report["release"],
            report["provenance"]["utc"],
        )
        if unique in seen:
            raise ValueError(
                "ambiguous final run: duplicate recorded time within release"
            )
        seen.add(unique)
        for metric in report["metrics"]:
            for side, record in metric["sides"].items():
                key = (report["provenance"]["benchmark"], metric["id"], side)
                previous = history.get(key, [])
                average = statistics.mean(previous) if previous else None
                value = record["aggregates"].get("median")
                if value is None:
                    value = record["aggregates"]["mean"]
                record.update(
                    historical_average=average,
                    historical_count=len(previous),
                    change_percent=((value / average - 1) * 100) if average else None,
                )
                history.setdefault(key, []).append(value)
        report["historical_rule"] = (
            "Mean of earlier campaign metric values, excluding this run; historical Monty values are original campaign means."
        )
        report["verdict_origin"] = (
            "Derived from current floors at conversion"
            if report["provenance"]["benchmark"] == "sqlite"
            else "Descriptive measurement; no threshold"
        )
        report["recorded_flag_note"] = (
            "Raw recorded passed=true differs from current floor verdict FAIL."
            if report["recorded_passed"] is True and report["verdict"] == "FAIL"
            else ""
        )
    return reports


def convert_file(root, path, benchmark, config):
    return next(
        r
        for r in conversions(root, config)
        if r["source"]["files"][0]["path"] == path
        and r["provenance"]["benchmark"] == benchmark
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    args = parser.parse_args()
    config = tomllib.loads((args.root / CONFIG).read_text())
    reports = conversions(args.root, config)
    for report in reports:
        target = (
            args.root
            / DATA_ROOT
            / report["provenance"]["benchmark"]
            / (report["provenance"]["campaign_id"] + "-report-2.json")
        )
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    from pages import build_pages

    build_pages(args.root, reports, config)
    print(f"Converted {len(reports)} retained campaigns; original audit unchanged")


if __name__ == "__main__":
    main()
