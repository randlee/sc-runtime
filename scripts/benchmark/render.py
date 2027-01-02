#!/usr/bin/env python3
"""Render measured benchmark panels using the shared sc-compose pack."""

import json
import math
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import tempfile

from thresholds import load_thresholds

ROOT = Path(__file__).resolve().parents[2]
PACK = ROOT / "scripts/benchmark/report_pack"
SITE = ROOT / "site/reports/benchmark"


def render(template, variables, target):
    charts = variables.get(
        "charts",
        variables.get("panel", {}).get(
            "charts", variables.get("page", {}).get("charts", [])
        ),
    )
    for chart in charts:
        chart["data_json"] = (
            json.dumps(chart["data"], ensure_ascii=True)
            .replace("<", "\\u003c")
            .replace(">", "\\u003e")
            .replace("&", "\\u0026")
        )
    with tempfile.NamedTemporaryFile(
        mode="w", suffix=".json", dir=SITE, encoding="utf-8"
    ) as handle:
        json.dump(variables, handle)
        handle.flush()
        subprocess.run(
            [
                "sc-compose",
                "render",
                "--root",
                str(ROOT),
                "--file",
                str(PACK / "templates" / template),
                "--var-file",
                handle.name,
                "--output",
                str(target),
            ],
            check=True,
        )


def body(path):
    text = path.read_text(encoding="utf-8")
    return text.split("<main>", 1)[1].split("</main>", 1)[0]


def has_host_window(window):
    """Require actual measurements, not just a window-shaped placeholder."""
    if not isinstance(window, dict) or "competing_cpu_max_of_endpoints" not in window:
        return False
    for boundary in ("start", "end"):
        sample = window.get(boundary)
        if not isinstance(sample, dict):
            return False
        load = sample.get("load1")
        cpus = sample.get("logical_cpus")
        rustc = sample.get("rustc_count")
        if (
            type(load) not in (int, float)
            or not math.isfinite(load)
            or load < 0
            or type(cpus) is not int
            or cpus <= 0
            or type(rustc) is not int
            or rustc < 0
            or "top_competing_process" not in sample
        ):
            return False
        process = sample["top_competing_process"]
        if process is not None and (
            not isinstance(process, dict)
            or type(process.get("pid")) is not int
            or not isinstance(process.get("command"), str)
            or type(process.get("cpu_percent")) not in (int, float)
            or not math.isfinite(process["cpu_percent"])
        ):
            return False
    maximum = window["competing_cpu_max_of_endpoints"]
    return maximum is None or (
        type(maximum) in (int, float) and math.isfinite(maximum) and maximum >= 0
    )


def apply_history(runs):
    """Compare only runs whose host windows were recorded."""
    history = {}
    for run in sorted(runs, key=lambda item: (item["time"], item["run"]["title"])):
        complete = has_host_window(run.get("host_window"))
        for row in run["run"]["rows"]:
            if len(row["cells"]) >= 11:
                row["cells"][9:11] = ["unavailable", "unavailable"]
        for chart in run["charts"]:
            for point in chart["data"]["points"]:
                key = (run["kind"], point["series"])
                previous = history.get(key, [])
                row = next(
                    (
                        r
                        for r in run["run"]["rows"]
                        if r["cells"][0].startswith(point["series"] + " / ")
                    ),
                    None,
                )
                if complete and row and previous:
                    average = statistics.mean(previous)
                    row["cells"][9] = (
                        f"{average:,.0f}"
                        if run["kind"] == "sqlite"
                        else f"{average:.2f}"
                    )
                    row["cells"][10] = (
                        f"{(point['median'] / average - 1) * 100:+.2f}%"
                        if average
                        else "unavailable"
                    )
                if complete:
                    history.setdefault(key, []).append(point["median"])


def apply_hook_thresholds(runs):
    ceilings = load_thresholds(ROOT)["hook"]
    for run in runs:
        if run["kind"] != "hook":
            continue
        verdicts = []
        series = set()
        for chart in run["charts"]:
            for point in chart["data"]["points"]:
                series.add(point["series"])
                ceiling = ceilings[point["series"]]
                point["ceiling"] = ceiling
                point["floor"] = None
                point["status"] = "PASS" if point["median"] <= ceiling else "FAIL"
                verdicts.append(point["status"])
                row = next(
                    (
                        item
                        for item in run["run"]["rows"]
                        if item["cells"][0].startswith(point["series"] + " / ")
                    ),
                    None,
                )
                if row:
                    row["cells"][8] = f"{ceiling:.2f}"
                    row["cells"][11] = point["status"]
                    row["verdict"] = point["status"]
        if run["run"]["verdict"] != "FAIL":
            run["run"]["verdict"] = (
                "PASS"
                if (
                    series
                    == {
                        f"{kind}-{state}"
                        for kind in ("monty", "python", "process")
                        for state in ("cold", "warm")
                    }
                    or series
                    == {
                        f"{kind}-{state}"
                        for kind in ("monty", "python3.11", "python3.15", "process")
                        for state in ("cold", "warm")
                    }
                )
                and len(series) == len(verdicts)
                and "FAIL" not in verdicts
                else "FAIL"
            )
        run["run"]["verdict_origin"] = "Median latency at or below configured ceilings"
        run["table_headers"][8] = "Threshold"
        run["what_is_tested"] = run["what_is_tested"].replace(
            "no latency threshold applies.",
            "Median latency is compared with configured ceilings.",
        )


def main():
    SITE.mkdir(parents=True, exist_ok=True)
    shutil.copytree(PACK / "assets", SITE / "assets", dirs_exist_ok=True)
    runs = [
        json.loads(path.read_text()) for path in sorted((SITE / "data").glob("*.json"))
    ]
    apply_hook_thresholds(runs)
    apply_history(runs)
    panels, links, recent = [], [], []
    for kind in sorted(
        {run["kind"] for run in runs}, key=lambda name: (name != "sqlite", name)
    ):
        selected = sorted(
            (r for r in runs if r["kind"] == kind),
            key=lambda r: r["time"],
            reverse=True,
        )
        groups, latest, untagged = {}, {}, []
        for run in selected:
            name = f"{kind}-{run['run']['title']}.xhtml"
            render("panel-run.xhtml.j2", run, SITE / name)
            release = run["release"]
            panel = {
                "content": body(SITE / name),
                "what_is_tested": run["what_is_tested"],
                "time": run["time"],
                "notes": run["run"]["notes"],
                "charts": run["charts"],
            }
            if kind == "monty":
                groups[run["run"]["title"]] = [panel]
                continue
            if release == "unavailable":
                untagged.append(panel)
                continue
            groups.setdefault(release, []).append(panel)
            key = release
            if key in latest and latest[key]["time"] == run["time"]:
                raise ValueError(f"tied final runs for {kind} {key}")
            latest.setdefault(key, run)
        if untagged and groups:

            def release_order(release):
                match = re.fullmatch(
                    r"benchmark-v(\d+)\.(\d+)\.(\d+)(?:-rc\.(\d+))?", release
                )
                if not match:
                    return (float("inf"), 0, 0, 0, 0)
                major, minor, patch = (int(x) for x in match.group(1, 2, 3))
                rc = match.group(4)
                return (major, minor, patch, 0 if rc is not None else 1, int(rc or 0))

            groups[min(groups, key=release_order)].extend(untagged)
        elif untagged:
            groups["untagged"] = untagged
        for release, group in groups.items():
            group.sort(key=lambda panel: panel["time"], reverse=True)
            slug = release
            name = f"{kind}-{slug}.html"
            render(
                "run-page.html.j2",
                {
                    "page": {
                        "title": f"{kind} · {release}",
                        "panels": group,
                        "charts": group[0]["charts"],
                        "what_is_tested": group[0]["what_is_tested"],
                        "notes": list(
                            dict.fromkeys(
                                note for panel in group for note in panel["notes"]
                            )
                        ),
                    }
                },
                SITE / name,
            )
            links.append({"label": f"{kind} · {release}", "href": name})
        newest = (
            max(latest.values(), key=lambda run: run["time"]) if latest else selected[0]
        )
        candidates = [
            point for chart in newest["charts"] for point in chart["data"]["points"]
        ]
        metric = next(
            (
                p
                for p in candidates
                if p["series"] == ("write" if kind == "sqlite" else "monty-warm")
            ),
            None,
        )
        value = (
            (
                f"{metric['median']:,.0f} row writes/s"
                if kind == "sqlite"
                else f"{metric['median']:.2f} ms"
            )
            if metric
            else "unavailable"
        )
        if kind == "monty":
            value = newest["run"]["rows"][0]["cells"][1]
        recent.append(
            {
                "cells": [
                    kind,
                    newest["release"],
                    metric["series"]
                    if metric
                    else ("sc_compose_cli_only" if kind == "monty" else "unavailable"),
                    value,
                    newest["run"]["verdict"],
                ],
                "href": (
                    f"monty-{newest['run']['title']}.html"
                    if kind == "monty"
                    else f"{kind}-{newest['release'] if newest['release'] != 'unavailable' else 'untagged'}.html"
                ),
            }
        )
        charts = {}
        for run in reversed(list(latest.values())):
            for chart in run["charts"]:
                points = [
                    p
                    for p in chart["data"]["points"]
                    if kind != "hook" or p["series"].endswith("-warm")
                ]
                if points:
                    title = f"{kind} / " + " + ".join(p["series"] for p in points)
                    item = charts.setdefault(
                        title,
                        {
                            "title": title,
                            "data": {"unit": chart["data"]["unit"], "points": []},
                        },
                    )
                    item["data"]["points"].extend(points)
        name = f"{kind}-summary.xhtml"
        render(
            "panel-type.xhtml.j2",
            {
                "panel": {
                    "title": kind,
                    "charts": list(charts.values()),
                    "what_is_tested": selected[0]["what_is_tested"],
                }
            },
            SITE / name,
        )
        panels.append({"content": body(SITE / name)})
    render(
        "summary.html.j2",
        {
            "page": {
                "title": "Benchmark results",
                "panels": panels,
                "links": sorted(links, key=lambda link: link["label"]),
                "recent": recent,
                "what_is_tested": "SQLite throughput, hook invocations through sc-cron, and historical sc-compose hook strategies.",
            }
        },
        SITE / "index.html",
    )


if __name__ == "__main__":
    main()
