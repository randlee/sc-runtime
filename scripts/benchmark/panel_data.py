"""Prepare measured values for the benchmark panel templates."""

import math
import re
import statistics
import json
from pathlib import Path


def machine_fields(host):
    path = (
        Path(__file__).resolve().parents[2]
        / "release/benchmark-provenance/rand-m5-20261208.json"
    )
    unavailable = [("Attestation", "unavailable")] + [
        (label, "unavailable") for label in ("Model", "CPU", "Cores", "Memory", "OS")
    ]
    if str(host).split(".")[0] != "rand-m5" or not path.is_file():
        return unavailable
    try:
        record = json.loads(path.read_text())
        commands = record["commands"]
        hardware = json.loads(commands["hardware"]["stdout"])
        cores = dict(
            line.split(": ", 1) for line in commands["cores"]["stdout"].splitlines()
        )
        version = dict(
            line.split(":", 1) for line in commands["os"]["stdout"].splitlines()
        )
        captured = record["captured_utc"]
        attestation = f"{record['classification']} · {captured} · {record['authority']}"
        suffix = " · attested at conversion (rand-m5)"
        return [
            ("Attestation", attestation),
            (
                "Model" + suffix,
                f"{hardware['machine_name']} ({hardware['machine_model']})",
            ),
            ("CPU" + suffix, hardware["chip_type"]),
            (
                "Cores" + suffix,
                f"{cores['hw.physicalcpu']} physical / {cores['hw.logicalcpu']} logical",
            ),
            ("Memory" + suffix, hardware["physical_memory"]),
            (
                "OS" + suffix,
                f"{version['ProductName'].strip()} {version['ProductVersion'].strip()} ({version['BuildVersion'].strip()})",
            ),
        ]
    except (OSError, ValueError, KeyError, TypeError):
        return unavailable


def pack_provenance(fields):
    """Keep provenance values and explanatory notes; labels live in the template."""
    names = {
        "Branch": "branch",
        "Commit": "commit",
        "Tag": "tag",
        "Toolchain": "toolchain",
        "Time (UTC)": "time",
        "Machine": "machine",
        "Account": "account",
        "Profile": "profile",
        "Harness": "harness",
        "Toolchain at commit": "toolchain_at_commit",
        "Model": "model",
        "CPU": "cpu",
        "Cores": "cores",
        "Memory": "memory",
        "OS": "os",
        "Hook Python": "hook_python",
    }
    values, notes = {}, []
    for label, value in fields:
        value = value or "unavailable"
        if label == "Attestation":
            if value != "unavailable":
                notes.append(
                    "As of 2026-12-08, the owner attested to these specifications and no reboot or upgrade since the historical runs."
                )
            continue
        base = label.split(" · ", 1)[0]
        if base == "Hook Python" and "attested at conversion (rand-m5); " in label:
            notes.append(
                "The historical hook Python value was inferred from the default path; no override was recorded."
            )
        if base in names:
            if base == "Machine" and value.split(".")[0] == "rand-m5":
                value = "rand-m5"
            values[names[base]] = (
                value.splitlines()[0] if base == "Toolchain" else value
            )
    return values, notes


def percentiles(values):
    values = sorted(values)

    def at(q):
        n = (len(values) - 1) * q
        lo, hi = math.floor(n), math.ceil(n)
        return values[lo] + (values[hi] - values[lo]) * (n - lo)

    return {
        "p1": at(0.01),
        "p10": at(0.1),
        "median": statistics.median(values),
        "p90": at(0.9),
        "p99": at(0.99),
    }


def metric(name, values, unit, payload, floor=None, scale=1):
    result = {key: value / scale for key, value in percentiles(values).items()}
    result.update(
        series=name,
        mean=statistics.mean([value / scale for value in values]),
        aggregate_p99=sorted(values)[math.ceil(len(values) * 0.99) - 1] / scale,
        floor=floor,
        id=payload["id"],
        release=payload.get("release", "unavailable"),
        time=payload.get("time", "unavailable"),
        status=payload["status"],
        label=payload.get("label", "unavailable"),
    )
    return result


HEADERS = [
    "Metric / unit",
    "Median",
    "Mean / observed",
    "p99",
    "Sigma",
    "Min",
    "Max",
    "Count",
    "Floor",
    "Prior average",
    "Change",
    "Result",
]


def make_vars(kind, campaign, identity, timestamp, status, measurements, error=""):
    """Turn one campaign's measured series into display values, retaining failures."""
    release = campaign.get("benchmark_tag") or "unavailable"
    label = (
        re.sub(r"^(\d+\.\d+)\.0(?=$|-)", r"\1", release.removeprefix("benchmark-v"))
        if release != "unavailable"
        else timestamp[5:7] + "/" + timestamp[:4]
    )
    base = {
        "id": identity,
        "release": release,
        "time": timestamp,
        "status": status,
        "label": label,
    }
    rows, groups = [], {}
    for measurement in measurements:
        name, unit, values, floor = measurement[:4]
        metric_status = measurement[4] if len(measurement) > 4 else status
        if isinstance(values, dict):
            required = (
                "min",
                "p1",
                "p10",
                "median",
                "mean",
                "p90",
                "p99",
                "max",
                "sigma",
                "sample_count",
            )
            if any(
                type(values.get(key)) not in (int, float)
                or not math.isfinite(values[key])
                for key in required
            ):
                continue
            point = {
                key: values[key]
                for key in ("p1", "p10", "median", "mean", "p90", "p99")
            }
            point.update(series=name, aggregate_p99=values["max"], floor=floor, **base)
            point["status"] = metric_status
            groups.setdefault("sqlite", []).append(point)
            row = [f"{name} / sc-runtime · {unit}"] + [
                f"{values[key]:,.0f}"
                for key in ("median", "mean", "max", "sigma", "min", "max")
            ]
            row += [
                str(values["sample_count"]),
                f"{floor:,.0f}",
                "unavailable",
                "unavailable",
                metric_status,
            ]
        else:
            if not values or any(
                type(value) not in (int, float) or not math.isfinite(value)
                for value in values
            ):
                continue
            scale = 1_000_000 if kind == "hook" else 1
            point = metric(name, values, unit, base, floor, scale)
            if kind == "hook":
                point["ceiling"] = floor
                point["floor"] = None
            point["status"] = metric_status
            group = name.split("-")[0] if kind == "hook" else "sqlite"
            groups.setdefault(group, []).append(point)
            ordered = sorted(values)

            def display(value):
                return f"{value:,.0f}" if kind == "sqlite" else f"{value:.2f}"

            row = [
                f"{name} / {group if kind == 'hook' else 'sc-runtime'} · {unit}",
                display(point["median"]),
                display(statistics.mean([value / scale for value in values])),
                display(ordered[math.ceil(len(ordered) * 0.99) - 1] / scale),
                display(statistics.pstdev([value / scale for value in values])),
                display(min(values) / scale),
                display(max(values) / scale),
                str(len(values)),
                display(floor) if floor is not None else "unavailable",
                "unavailable",
                "unavailable",
                metric_status,
            ]
        rows.append({"cells": row})
    charts = [
        {
            "title": f"{kind} / " + " + ".join(p["series"] for p in points),
            "data": {
                "unit": "ms" if kind == "hook" else "row writes/s",
                "points": points,
            },
        }
        for group, points in groups.items()
    ]
    fields = [
        ("Branch", campaign.get("branch")),
        ("Commit", campaign.get("git_sha")),
        ("Tag", release),
        ("Toolchain · recorded at run", campaign.get("rustc")),
        ("Time (UTC)", timestamp),
        ("Machine", campaign.get("host")),
        ("Account", campaign.get("account")),
        ("Profile", campaign.get("cargo_profile")),
        ("Harness", campaign.get("harness")),
        ("Toolchain at commit", campaign.get("toolchain_at_commit")),
    ]
    fields.extend(machine_fields(campaign.get("host")))
    if kind == "hook":
        pythons = campaign.get("hook_pythons")
        version = campaign.get("hook_python") or "unavailable"
        interpreter = campaign.get("hook_python_interpreter") or "unavailable"
        if pythons:
            version = "; ".join(
                f"{info['version']} · {info['path']}" for info in pythons.values()
            )
            fields.append(("Hook Python · recorded at run", version))
        else:
            fields.append(
                ("Hook Python · recorded at run", f"{version} · {interpreter}")
            )
    provenance, notes = pack_provenance(fields)
    return {
        "kind": kind,
        **(
            {"host_window": campaign["host_window"]}
            if "host_window" in campaign
            else {}
        ),
        "release": release,
        "time": timestamp,
        "run": {
            "title": identity,
            "time": timestamp,
            "verdict": status,
            "verdict_origin": (
                "Median latency at or below configured ceilings"
                if kind == "hook"
                else "Current throughput floors, zero errors and equal row accounting"
            ),
            "note": error,
            "rows": rows,
            "provenance": provenance,
            "notes": notes,
        },
        "table_headers": [
            "MEAN"
            if value == "Mean / observed"
            else "Threshold"
            if kind == "hook" and value == "Floor"
            else value
            for value in HEADERS
        ],
        "charts": charts,
    }
