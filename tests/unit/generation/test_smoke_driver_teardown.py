"""Desktop smoke teardown ends every process that holds the driver's pipe."""

import os
import queue
import signal
import subprocess
import sys
import threading
import types
import unittest
from pathlib import Path

from tests.integration.generation.owned_process import HANG_GUARD

ROOT = Path(__file__).resolve().parents[3]
DRIVER = ROOT / "template/crates/desktop/tests/smoke_driver.py"

# The session leader starts a middle process, which starts the pipe holder.
# Terminating only the leader's direct child leaves the grandchild holding
# stdout (like the desktop app outliving tauri-driver).
MIDDLE = """
import subprocess, sys
child = subprocess.Popen([sys.executable, '-c', 'import threading; threading.Event().wait()'])
print(child.pid, flush=True)
child.wait()
"""
LEADER = f"""
import subprocess, sys
subprocess.Popen([sys.executable, '-c', {MIDDLE!r}]).wait()
"""


def load_driver():
    # Loading template source must not leave bytecode for cargo-generate to render.
    module = types.ModuleType("smoke_driver")
    exec(compile(DRIVER.read_bytes(), str(DRIVER), "exec"), module.__dict__)
    return module


class SmokeTeardownTests(unittest.TestCase):
    def test_stop_ends_a_grandchild_that_holds_stdout(self):
        stop = load_driver().stop
        driver = subprocess.Popen(
            [sys.executable, "-c", LEADER],
            stdout=subprocess.PIPE,
            text=True,
            start_new_session=True,
        )
        ready = queue.SimpleQueue()

        def read_output():
            ready.put(driver.stdout.readline())
            driver.stdout.read()

        reader = threading.Thread(target=read_output, daemon=True)
        stopper = threading.Thread(target=stop, args=(driver, reader), daemon=True)
        try:
            reader.start()
            try:
                grandchild = int(ready.get(timeout=HANG_GUARD))
            except queue.Empty:
                self.fail(f"driver {driver.pid} did not report the grandchild PID")
            stopper.start()
            # Failure-only guard: correct stop() returns once the group is dead.
            stopper.join(HANG_GUARD)
            self.assertFalse(
                stopper.is_alive(), "stop() blocked on a surviving grandchild"
            )
            self.assertFalse(reader.is_alive())
            # EOF means every holder of the pipe, the grandchild included, is gone.
            self.assertIsNotNone(driver.returncode)
            self.assertGreater(grandchild, 0)
        finally:
            # A failing negative control must also release its blocked threads.
            if driver.returncode is None or reader.is_alive():
                try:
                    os.killpg(driver.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                driver.wait(timeout=HANG_GUARD)
            if stopper.ident is not None:
                stopper.join(HANG_GUARD)
            if reader.ident is not None:
                reader.join(HANG_GUARD)
                self.assertFalse(reader.is_alive(), "driver stdout remained open")
            driver.stdout.close()


if __name__ == "__main__":
    unittest.main()
