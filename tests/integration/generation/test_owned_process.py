"""Causal witnesses for the shared test command owner."""

import os
import errno
import queue
import signal
import socket
import subprocess
import sys
import threading
import unittest
from unittest import mock

try:
    from tests.integration.generation import owned_process
except ModuleNotFoundError:
    import owned_process

run = owned_process.run
GUARD = owned_process.FAILURE_GUARD  # Failure-only test hang guard.


class OwnedProcessTests(unittest.TestCase):
    def test_success_keeps_output(self):
        result = run(
            [sys.executable, "-c", "print('owned completion')"],
            timeout=GUARD,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertEqual(result.stdout, "owned completion\n")

    def test_child_receives_only_declared_environment(self):
        code = "import json, os; print(json.dumps(dict(os.environ)))"
        with mock.patch.dict(
            os.environ, {"UNDECLARED_TEST_SECRET": "host", "GIT_CONFIG_COUNT": "1"}
        ):
            result = run(
                [sys.executable, "-c", code],
                timeout=GUARD,
                capture_output=True,
                text=True,
                check=True,
            )
            import json

            child = json.loads(result.stdout)
            self.assertNotIn("UNDECLARED_TEST_SECRET", child)
            self.assertNotIn("GIT_CONFIG_COUNT", child)
            self.assertEqual(child["USER"], "sc-runtime-test")
            self.assertEqual(child["USERNAME"], "sc-runtime-test")
        result = run(
            [sys.executable, "-c", code],
            timeout=GUARD,
            env={"DECLARED": "value"},
            capture_output=True,
            text=True,
            check=True,
        )
        child = json.loads(result.stdout)
        self.assertEqual(child["DECLARED"], "value")
        self.assertNotIn("UNDECLARED_TEST_SECRET", child)

    def test_cargo_build_jobs_is_forwarded_without_unrelated_environment(self):
        with mock.patch.dict(
            os.environ,
            {"CARGO_BUILD_JOBS": "4", "UNDECLARED_TEST_SECRET": "host"},
            clear=True,
        ):
            for environment in (
                owned_process.tool_environment(),
                owned_process.generated_environment(),
            ):
                self.assertEqual(environment.get("CARGO_BUILD_JOBS"), "4")
                self.assertNotIn("UNDECLARED_TEST_SECRET", environment)

    @unittest.skipUnless(os.name == "posix", "killpg is a Unix primitive")
    def test_exiting_group_permission_error_still_reaps_the_leader(self):
        child = mock.Mock(pid=123)
        child.poll.return_value = 0
        child.returncode = 0
        child.wait.return_value = 0
        with (
            mock.patch.object(owned_process.subprocess, "Popen", return_value=child),
            mock.patch.object(
                owned_process.os,
                "killpg",
                side_effect=PermissionError(errno.EPERM, "exiting group"),
            ),
        ):
            result = run(["controlled"], timeout=GUARD)
        self.assertEqual(result.returncode, 0)
        child.wait.assert_called_with(timeout=owned_process.FAILURE_GUARD)

    @unittest.skipUnless(os.name == "posix", "killpg is a Unix primitive")
    def test_other_permission_failures_are_preserved(self):
        child = mock.Mock(pid=123)
        child.poll.return_value = 0
        failure = PermissionError(errno.EACCES, "denied")
        with (
            mock.patch.object(owned_process.subprocess, "Popen", return_value=child),
            mock.patch.object(owned_process.os, "killpg", side_effect=failure),
        ):
            with self.assertRaises(PermissionError) as caught:
                run(["controlled"], timeout=GUARD)
        self.assertIs(caught.exception, failure)

    @unittest.skipUnless(os.name == "posix", "nested group lookup uses getpgrp")
    def test_group_setup_failure_does_not_launch_unprotected_child(self):
        failure = RuntimeError("controlled group lookup failure")
        with (
            mock.patch.dict(os.environ, {owned_process._MARKER: "1"}),
            mock.patch.object(owned_process.os, "getpgrp", side_effect=failure),
            mock.patch.object(owned_process.subprocess, "Popen") as launch,
        ):
            with self.assertRaises(RuntimeError) as caught:
                run(["controlled"], timeout=GUARD)
        self.assertIs(caught.exception, failure)
        launch.assert_not_called()

    @unittest.skipUnless(
        os.name == "posix", "constructor cancellation uses Unix group signals"
    )
    def test_constructor_cancellation_restores_handler_and_reaps(self):
        child = mock.Mock(pid=123, returncode=-signal.SIGKILL)
        child.poll.return_value = -signal.SIGKILL
        child.wait.return_value = -signal.SIGKILL

        def stop(number, _frame):
            raise SystemExit(128 + number)

        def launch(*_args, **_kwargs):
            signal.raise_signal(signal.SIGTERM)
            return child

        original = signal.signal(signal.SIGTERM, stop)
        try:
            with (
                mock.patch.dict(os.environ, {}, clear=True),
                mock.patch.object(
                    owned_process.subprocess, "Popen", side_effect=launch
                ),
                mock.patch.object(owned_process.os, "killpg") as kill,
            ):
                with self.assertRaises(SystemExit) as caught:
                    run(["controlled"], timeout=GUARD)
            self.assertEqual(caught.exception.code, 128 + signal.SIGTERM)
            self.assertIs(signal.getsignal(signal.SIGTERM), stop)
            kill.assert_called_once_with(child.pid, signal.SIGKILL)
            child.wait.assert_called_once_with(timeout=GUARD)
        finally:
            signal.signal(signal.SIGTERM, original)

    @unittest.skipUnless(
        os.name == "posix", "constructor cancellation uses Unix handlers"
    )
    def test_constructor_failure_restores_handler(self):
        def stop(_number, _frame):
            pass

        original = signal.signal(signal.SIGTERM, stop)
        failure = OSError("controlled launch failure")
        try:
            with mock.patch.object(
                owned_process.subprocess, "Popen", side_effect=failure
            ):
                with self.assertRaises(OSError) as caught:
                    run(["controlled"], timeout=GUARD)
            self.assertIs(caught.exception, failure)
            self.assertIs(signal.getsignal(signal.SIGTERM), stop)
        finally:
            signal.signal(signal.SIGTERM, original)

    @unittest.skipUnless(
        os.name == "posix", "constructor cancellation uses Unix handlers"
    )
    def test_constructor_failure_replays_deferred_signal(self):
        observed = []

        def stop(number, _frame):
            observed.append(number)
            raise SystemExit(128 + number)

        def launch(*_args, **_kwargs):
            signal.raise_signal(signal.SIGTERM)
            raise OSError("controlled launch failure after signal")

        original = signal.signal(signal.SIGTERM, stop)
        try:
            with mock.patch.object(
                owned_process.subprocess, "Popen", side_effect=launch
            ):
                with self.assertRaises(SystemExit) as caught:
                    run(["controlled"], timeout=GUARD)
            self.assertEqual(caught.exception.code, 128 + signal.SIGTERM)
            self.assertEqual(observed, [signal.SIGTERM])
            self.assertIs(signal.getsignal(signal.SIGTERM), stop)
        finally:
            signal.signal(signal.SIGTERM, original)

    def test_reap_expiry_names_the_leader_and_group(self):
        child = mock.Mock(pid=123)
        child.wait.side_effect = subprocess.TimeoutExpired("controlled", GUARD)
        with self.assertRaisesRegex(RuntimeError, "pid 123.*group 123"):
            owned_process._reap(child)

    def witness(self, failure, runner=run):
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(GUARD)
        ready, exited = threading.Event(), threading.Event()
        messages = queue.Queue()

        def observe():
            stage = "accept descendant connection"
            try:
                connection, _ = listener.accept()
                with connection:
                    connection.settimeout(GUARD)
                    stream = connection.makefile("rb")
                    stage = "read descendant readiness"
                    line = stream.readline()
                    if line == b"CANCEL\n":
                        return
                    messages.put(int(line))
                    connection.sendall(b"1")
                    ready.set()
                    stage = "observe descendant exit"
                    try:
                        closing = connection.recv(1)
                    except ConnectionResetError:
                        closing = b""
                    if not closing:
                        exited.set()
            except BaseException as error:
                print(
                    f"observer {stage} failed: {error!r}", file=sys.stderr, flush=True
                )
                messages.put(AssertionError(f"{stage} failed: {error}"))
                ready.set()

        observer = threading.Thread(target=observe)
        observer.start()
        child_code = (
            "import os,socket,sys,threading\n"
            "s=socket.create_connection(('127.0.0.1',int(sys.argv[1])))\n"
            "s.sendall((str(os.getpid())+'\\n').encode()); assert s.recv(1)==b'1'\n"
            "print('ready',flush=True); threading.Event().wait()\n"
        )
        parent_code = (
            "import subprocess,sys,threading\n"
            "p=subprocess.Popen([sys.executable,'-c',sys.argv[1],sys.argv[2]],stdout=subprocess.PIPE,text=True)\n"
            "assert p.stdout.readline().strip()=='ready'\n"
            "print('parent output',flush=True)\n"
            + ("raise SystemExit(7)\n" if failure else "threading.Event().wait()\n")
        )
        pid = None
        try:
            args = [
                sys.executable,
                "-c",
                parent_code,
                child_code,
                str(listener.getsockname()[1]),
            ]

            def expire_after_ready(process, timeout):
                if not ready.wait(GUARD):
                    raise AssertionError("HANG waiting for descendant readiness")
                raise subprocess.TimeoutExpired(args, timeout)

            if failure:
                result = runner(
                    args,
                    timeout=GUARD,
                    stdin=subprocess.DEVNULL,
                    capture_output=True,
                    text=True,
                )
                self.assertEqual(result.returncode, 7)
                self.assertIn("parent output", result.stdout)
            else:
                with mock.patch.object(
                    owned_process, "_wait", side_effect=expire_after_ready
                ):
                    with self.assertRaises(subprocess.TimeoutExpired):
                        runner(
                            args,
                            timeout=GUARD,
                            stdin=subprocess.DEVNULL,
                            capture_output=True,
                            text=True,
                        )
            pid = messages.get(timeout=GUARD)
            if isinstance(pid, BaseException):
                raise pid
            if failure and os.name == "nt":
                self.assertIs(
                    result.cleanup, owned_process.Cleanup.WINDOWS_POST_EXIT_UNCONFIRMED
                )
                subprocess.run(
                    ["taskkill", "/PID", str(pid), "/T", "/F"],
                    check=True,
                    capture_output=True,
                    timeout=GUARD,
                    env=owned_process.tool_environment(),
                )
            self.assertTrue(
                exited.wait(GUARD), f"HANG waiting for descendant {pid} exit"
            )
        finally:
            if pid is not None and isinstance(pid, int) and not exited.is_set():
                if os.name == "nt":
                    subprocess.run(
                        ["taskkill", "/PID", str(pid), "/T", "/F"],
                        capture_output=True,
                        timeout=GUARD,
                        env=owned_process.tool_environment(),
                    )
                else:
                    try:
                        os.kill(pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
            if observer.is_alive() and not ready.is_set():
                with socket.create_connection(
                    listener.getsockname(), timeout=GUARD
                ) as cancel:
                    cancel.sendall(b"CANCEL\n")
            observer.join(GUARD)
            listener.close()
            self.assertFalse(observer.is_alive(), "HANG reclaiming readiness observer")

    def test_guard_reaps_ready_descendant(self):
        self.witness(False)

    def test_nonzero_reaps_ready_descendant(self):
        self.witness(True)

    def test_generated_guard_reaps_ready_descendant(self):
        self.witness(False, owned_process.run_generated)

    def test_generated_nonzero_reaps_ready_descendant(self):
        self.witness(True, owned_process.run_generated)


if __name__ == "__main__":
    unittest.main()
