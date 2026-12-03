"""Cancellation reaps a ready installer tree before deleting its environment."""

import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import unittest

from tests.integration.generation.owned_process import FAILURE_GUARD, tool_environment

ROOT = Path(__file__).resolve().parents[3]


class ReleaseContractRunnerTests(unittest.TestCase):
    @unittest.skipUnless(
        os.name == "posix", "SIGTERM ownership witness uses Unix sessions"
    )
    def test_ready_hanging_installer_is_stopped_before_environment_cleanup(self):
        with (
            tempfile.TemporaryDirectory(
                prefix="release-contract-witness-"
            ) as directory,
            socket.socket() as listener,
        ):
            root = Path(directory)
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)
            listener.settimeout(FAILURE_GUARD)  # Failure-only readiness guard.
            ready, cleanup = root / "ready.json", root / "cleanup.json"
            child = root / "child.py"
            child.write_text(
                "import json, os, pathlib, socket, sys, threading\n"
                "pathlib.Path(sys.argv[1]).write_text(json.dumps({'pids':[int(sys.argv[2]),os.getpid()],'sid':os.getsid(0)}))\n"
                f"with socket.create_connection(('127.0.0.1', int(sys.argv[3])), timeout={FAILURE_GUARD}) as sock:\n"
                "    sock.sendall(b'R'); assert sock.recv(1) == b'!';\n"
                "threading.Event().wait()\n"
            )
            installer = root / "installer.py"
            installer.write_text(
                f"#!{sys.executable}\n"
                "import os, pathlib, subprocess, sys, threading\n"
                f"child={str(child)!r}; ready={str(ready)!r}; port={listener.getsockname()[1]}\n"
                "subprocess.Popen([sys.executable, child, ready, str(os.getpid()), str(port)])\n"
                "threading.Event().wait()\n"
            )
            creator = root / "creator.py"
            creator.write_text(
                f"#!{sys.executable}\n"
                "import pathlib, shutil, sys\n"
                "destination=pathlib.Path(sys.argv[-1]); (destination/'bin').mkdir(parents=True)\n"
                f"shutil.copyfile({str(installer)!r}, destination/'bin/python')\n"
                "(destination/'bin/python').chmod(0o755)\n"
            )
            creator.chmod(0o755)
            # Observe cleanup ordering in the real controller process, without
            # replacing the helper or its process/session cleanup machinery.
            controller = f"""
import importlib.util, json, pathlib, subprocess, sys
spec=importlib.util.spec_from_file_location('contracts', {str(ROOT / "scripts/check_release_contract_sources.py")!r})
module=importlib.util.module_from_spec(spec); spec.loader.exec_module(module)
module.PYTHON={str(creator)!r}
wait_results=[]
original_wait=subprocess.Popen.wait
def observe_wait(child, *args, **kwargs):
    status=original_wait(child, *args, **kwargs)
    wait_results.append({{'pid':child.pid, 'returncode':status}})
    return status
subprocess.Popen.wait=observe_wait
original=module.tempfile.TemporaryDirectory
class ObservedDirectory(original):
    def cleanup(self):
        pathlib.Path({str(cleanup)!r}).write_text(json.dumps({{'leader_wait_results':wait_results, 'environment':self.name}}))
        super().cleanup()
module.tempfile.TemporaryDirectory=ObservedDirectory
sys.exit(module.main())
"""
            env = {
                **tool_environment(),
                "RUNNER_TEMP": str(root),
                "PYTHONDONTWRITEBYTECODE": "1",
            }
            env.pop("SC_RUNTIME_TEST_OWNED_SESSION", None)
            process = subprocess.Popen(
                [sys.executable, "-c", controller],
                cwd=ROOT,
                env=env,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                start_new_session=True,
            )
            try:
                try:
                    connection, _ = listener.accept()
                except TimeoutError as error:
                    self.fail(
                        f"installer descendant readiness accept timed out: {error}"
                    )
                with connection:
                    connection.settimeout(FAILURE_GUARD)
                    try:
                        self.assertEqual(
                            connection.recv(1), b"R", "installer descendant readiness"
                        )
                    except TimeoutError as error:
                        self.fail(
                            f"installer descendant readiness receive timed out: {error}"
                        )
                    connection.sendall(b"!")
                self.assertIsNone(
                    process.poll(), "controller exited before cancellation"
                )
                self.assertEqual(len(list(root.glob("sc-release-contracts-*"))), 1)
                process.send_signal(signal.SIGTERM)
                _, errors = process.communicate(timeout=FAILURE_GUARD)
                self.assertEqual(
                    process.returncode, 128 + signal.SIGTERM, errors.decode()
                )
                observed = json.loads(cleanup.read_text())
                leader = json.loads(ready.read_text())["pids"][0]
                self.assertIn(
                    {"pid": leader, "returncode": -signal.SIGKILL},
                    observed["leader_wait_results"],
                )
                self.assertFalse(Path(observed["environment"]).exists())
                self.assertFalse(list(root.glob("sc-release-contracts-*")))
            finally:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=FAILURE_GUARD)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=FAILURE_GUARD)
                if ready.exists():
                    witness = json.loads(ready.read_text())
                    for pid in witness["pids"]:
                        try:
                            if os.getsid(pid) == witness["sid"]:
                                os.kill(pid, signal.SIGKILL)
                        except ProcessLookupError:
                            pass
                process.stderr.close()
