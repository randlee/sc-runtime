"""Benchmark host-window capture and comparison behavior."""

import copy
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/benchmark"))
from host_window import make_window, snapshot
from panel_data import make_vars
from render import apply_history


class HostWindowTests(unittest.TestCase):
    def test_snapshot_excludes_runner_processes(self):
        output = "1 0 0.1 init\n10 1 2.0 python\n11 10 10.0 ps\n20 1 96.5 /System/spotlightknowledged\n21 1 1.0 /usr/bin/rustc\n"
        with (
            patch("host_window.subprocess.run") as command,
            patch("host_window.os.getpid", return_value=10),
            patch("host_window.os.cpu_count", return_value=8),
            patch("host_window.os.getloadavg", return_value=(2.5, 2, 1)),
        ):
            command.return_value.stdout = output
            result = snapshot()
        self.assertEqual(result["load1"], 2.5)
        self.assertEqual(result["logical_cpus"], 8)
        self.assertEqual(result["rustc_count"], 1)
        self.assertEqual(result["top_competing_process"]["pid"], 20)
        self.assertEqual(result["top_competing_process"]["cpu_percent"], 96.5)

    def test_endpoint_max_is_not_reported_as_a_run_peak(self):
        start = {"top_competing_process": {"cpu_percent": 12.0}}
        end = {"top_competing_process": {"cpu_percent": 23.0}}
        self.assertEqual(
            make_window(start, end)["competing_cpu_max_of_endpoints"], 23.0
        )

    def test_history_requires_complete_windows_on_both_panels(self):
        endpoint = {
            "load1": 1.0,
            "logical_cpus": 8,
            "rustc_count": 0,
            "top_competing_process": {
                "pid": 12,
                "cpu_percent": 1.0,
                "command": "other",
            },
        }
        window = make_window(endpoint, endpoint)

        def panel(name, time, value, host_window=None):
            campaign = {} if host_window is None else {"host_window": host_window}
            return make_vars(
                "sqlite",
                campaign,
                name,
                time,
                "PASS",
                [("write", "row writes/s", [value], 1)],
            )

        old = panel("old", "2026-01-01", 100)
        first = panel("first", "2026-01-02", 200, window)
        partial = panel("partial", "2026-01-03", 1000, {"start": endpoint})
        last = panel("last", "2026-01-04", 300, copy.deepcopy(window))
        old["run"]["rows"][0]["cells"][9:11] = ["100", "+2%"]
        apply_history([last, old, partial, first])
        for run in (old, first, partial):
            self.assertEqual(
                run["run"]["rows"][0]["cells"][9:11], ["unavailable", "unavailable"]
            )
        self.assertEqual(last["run"]["rows"][0]["cells"][9:11], ["200", "+50.00%"])


if __name__ == "__main__":
    unittest.main()
