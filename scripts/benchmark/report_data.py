"""Build report data as part of benchmark execution."""

import math
import statistics


def sqlite_sample_count(payload):
    counts = {None: 10, 1: 10, 2: 11}
    fmt = payload.get("format")
    if type(fmt) is bool or fmt not in counts:
        raise ValueError(f"unknown SQLite campaign format {fmt!r}")
    return counts[fmt]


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


def chart_percentiles(values):
    ordered = sorted(values)
    if not ordered or any(
        type(v) not in (int, float) or not math.isfinite(v) for v in ordered
    ):
        raise ValueError("chart percentiles require finite observations")
    result = {}
    for key, p in (("p01", 0.01), ("p10", 0.10), ("p90", 0.90), ("p99", 0.99)):
        h = (len(ordered) - 1) * p
        lo = math.floor(h)
        hi = math.ceil(h)
        result[key] = ordered[lo] + (ordered[hi] - ordered[lo]) * (h - lo)
    return result


def build_report(payload, benchmark, campaign_id, config):
    stamp = campaign_id.split("-")[0]
    utc = (
        payload.get("utc")
        or f"{stamp[:4]}-{stamp[4:6]}-{stamp[6:8]}T{stamp[9:11]}:{stamp[11:13]}:{stamp[13:15]}Z"
    )
    result = dict(
        schema="sc-bench-report/2",
        revision=4,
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
        format=payload.get("format"),
        error=payload.get("error"),
        percentile_method="p10/p90 and p01/p99 use type-7 linear percentiles",
        historical_rule="",
        verdict_origin="recorded at run",
        recorded_flag_note="",
        verdict="MEASURED",
        rule="Descriptive measurement; no threshold",
    )
    if benchmark == "hook" and isinstance(payload.get("python"), dict):
        result["provenance"]["python"] = dict(
            value=payload["python"]["version"],
            classification="recorded at run",
            interpreter=payload["python"]["interpreter"],
        )
    if benchmark == "hook" and isinstance(payload.get("python"), list):
        result["provenance"]["python_versions"] = payload["python"]
    if benchmark == "sqlite":
        result["provenance"].update(
            profile="release",
            harness=config["sqlite"]["harness"],
            runtime_sha256=payload.get("runtime_sha256"),
        )
        sqlite_sample_count(payload)
        for case, data in payload.get("cases", {}).items():
            runs = []
            for sample in data["runs"]["sc-runtime"]:
                interval = stats(sample["interval_rates"])
                run = {
                    k: sample[k]
                    for k in (
                        "repetition",
                        "execution_index",
                        "case",
                        "side",
                        "seconds",
                        "admitted",
                        "completed",
                        "rows_found",
                        "errors",
                        "interval_count",
                        "interval_rates",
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
                    sides={
                        "sc-runtime": dict(
                            runs=runs,
                            aggregates=aggregate,
                            chart_percentiles=chart_percentiles(
                                [r["value"] for r in runs]
                            ),
                        )
                    },
                )
            )
        result["verdict"] = (
            "PASS" if all(m["verdict"] == "PASS" for m in result["metrics"]) else "FAIL"
        )
        result["rule"] = (
            "Current throughput floors, zero errors and equal row accounting"
        )
        errors = sum(
            sample.get("errors", 0)
            for case in payload.get("cases", {}).values()
            for runs in case["runs"].values()
            for sample in runs
        )
        if errors:
            result["error"] = (
                f"SQLite errors or row accounting mismatch: {errors} errors recorded"
            )
            result["verdict"] = "FAIL"
    elif benchmark == "hook":
        versions = (
            {
                item["interpreter"]: ".".join(
                    item["version"].split()[-1].split(".")[:2]
                )
                for item in payload.get("python", [])
            }
            if isinstance(payload.get("python"), list)
            else {}
        )
        for case in payload.get("cases", []):
            kind = case["kind"]
            if kind == "python" and case.get("interpreter") in versions:
                kind += versions[case["interpreter"]]
            for state in ("cold", "warm"):
                samples = case[state + "_ns"]
                aggregate = stats([v / 1_000_000 for v in samples])
                aggregate["median"] = statistics.median(samples) / 1_000_000
                aggregate["p99"] = (
                    sorted(samples)[math.ceil(len(samples) * 0.99) - 1] / 1_000_000
                )
                result["metrics"].append(
                    dict(
                        id=kind + "-" + state,
                        unit="ms",
                        direction="lower",
                        floor=None,
                        rule="No latency threshold",
                        verdict="MEASURED",
                        input=case["input"],
                        output=case["output"],
                        sides={
                            kind: dict(
                                samples=samples,
                                sample_unit="ns",
                                runs=[],
                                aggregates=aggregate,
                                chart_percentiles={
                                    k: v / 1_000_000
                                    for k, v in chart_percentiles(samples).items()
                                },
                            )
                        },
                    )
                )
    else:
        raise ValueError("unknown benchmark " + benchmark)
    if payload.get("error") and not (
        benchmark == "sqlite"
        and payload.get("format") in (None, 1)
        and payload["error"] == "SQLite campaign did not pass"
    ):
        result["verdict"] = "FAIL"
        result["error"] = payload["error"]
    elif result.get("error") == "SQLite campaign did not pass":
        result["error"] = None
    return result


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
        report.setdefault("verdict_origin", "recorded at run")
        report.setdefault("recorded_flag_note", "")
    return reports


def finish_report(root, report, config):
    """Add the template fields to the measured data without another page file."""
    import json
    import sys
    from pathlib import Path

    root = Path(root)
    sys.path.insert(0, str(root / "scripts/reports/benchmark"))
    from pages import build_pages

    latest = {}
    for path in (root / "site/reports/benchmark/data").glob("*/*-report-*.json"):
        other = json.loads(path.read_text())
        key = (other["provenance"]["benchmark"], other["provenance"]["campaign_id"])
        if key not in latest or other["revision"] > latest[key]["revision"]:
            latest[key] = other
    key = (report["provenance"]["benchmark"], report["provenance"]["campaign_id"])
    latest[key] = report
    pages = build_pages(
        root, annotate(list(latest.values())), config, write_index=False
    )
    name = key[0] + "-" + key[1]
    if name not in pages:
        raise ValueError(
            "campaign must have a release tag and be newest in its release"
        )
    report.update(pages[name])
    return report
