"""Desktop smoke teardown ends every process that holds the driver's pipe."""

import subprocess
import sys
import threading
import types
import unittest
from pathlib import Path

from tests.integration.generation.owned_process import HANG_GUARD

ROOT = Path(__file__).resolve().parents[3]
DRIVER = ROOT / "template/crates/desktop/tests/smoke_driver.py"

# Session leader standing in for strace: it starts a grandchild that inherits
# stdout and blocks forever on an event nobody sets, so it outlives its parent
# (like the desktop app outliving tauri-driver). Only killing the whole process
# group lets the pipe close.
LEADER = """
import subprocess, sys
child = subprocess.Popen([sys.executable, '-c', 'import threading; threading.Event().wait()'])
print(child.pid, flush=True)
child.wait()
"""


def load_driver():
    # Loading template source must not leave bytecode for cargo-generate to render.
    module = types.ModuleType("smoke_driver")
    exec(compile(DRIVER.read_bytes(), str(DRIVER), "exec"), module.__dict__)
    return module


class SmokeTeardownTests(unittest.TestCase):
    def test_stop_ends_a_grandchild_that_holds_stdout(self):
        driver = subprocess.Popen(
            [sys.executable, "-c", LEADER],
            stdout=subprocess.PIPE,
            text=True,
            start_new_session=True,
        )
        # Readiness is the grandchild's pid on stdout, not elapsed time.
        grandchild = int(driver.stdout.readline())
        reader = threading.Thread(target=driver.stdout.read, daemon=True)
        reader.start()

        stopper = threading.Thread(target=load_driver().stop, args=(driver, reader))
        stopper.start()
        # Failure-only guard: a correct stop() returns once the group is dead.
        stopper.join(HANG_GUARD)

        self.assertFalse(stopper.is_alive(), "stop() blocked on a surviving grandchild")
        self.assertFalse(reader.is_alive())
        # The reader returning means every holder of the pipe, the grandchild
        # included, is gone.
        self.assertIsNotNone(driver.returncode)
        self.assertGreater(grandchild, 0)


if __name__ == "__main__":
    unittest.main()
