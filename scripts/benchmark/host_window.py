"""Record host activity at the boundaries of a benchmark campaign."""

import os
import subprocess
from pathlib import Path


def snapshot():
    """Capture one point in time; this is not an in-campaign peak."""
    output = subprocess.run(
        ["ps", "-axo", "pid=,ppid=,pcpu=,comm="],
        check=True,
        text=True,
        capture_output=True,
    ).stdout
    processes = []
    for line in output.splitlines():
        parts = line.strip().split(None, 3)
        if len(parts) != 4:
            raise ValueError(f"invalid ps output: {line!r}")
        pid, parent, cpu, command = parts
        processes.append((int(pid), int(parent), float(cpu), command))
    own = {os.getpid()}
    parents = {pid: parent for pid, parent, _, _ in processes}
    current = os.getpid()
    while current in parents and parents[current] not in own and parents[current] > 0:
        current = parents[current]
        own.add(current)
    # Exclude descendants of the runner as well as its ancestors and ps itself.
    descendants = {os.getpid()}
    while True:
        expanded = descendants | {
            pid for pid, parent, _, _ in processes if parent in descendants
        }
        if expanded == descendants:
            break
        descendants = expanded
    own |= descendants
    competing = [p for p in processes if p[0] not in own]
    top = max(competing, key=lambda p: p[2], default=None)
    cpus = os.cpu_count()
    if cpus is None:
        raise ValueError("logical CPU count unavailable")
    return {
        "load1": os.getloadavg()[0],
        "logical_cpus": cpus,
        "top_competing_process": (
            {"pid": top[0], "cpu_percent": top[2], "command": top[3]} if top else None
        ),
        "rustc_count": sum(Path(p[3]).name == "rustc" for p in processes),
    }


def make_window(start, end):
    cpus = [
        item["top_competing_process"]["cpu_percent"]
        for item in (start, end)
        if item["top_competing_process"] is not None
    ]
    return {
        "start": start,
        "end": end,
        "competing_cpu_max_of_endpoints": max(cpus, default=None),
    }
