"""Controlled witnesses for the native console driver's message decisions."""

from concurrent.futures import Future
import importlib.util
import io
import os
from pathlib import Path
import socket
import subprocess
import sys
import threading
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location(
    "windows_console_driver", ROOT / "crates/sc-runtime/tests/windows_console_driver.py"
)
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)


class ConsoleMessageTests(unittest.TestCase):
    def listener(self, notices):
        stream = mock.Mock()
        stream.makefile.return_value = notices
        listener = mock.Mock()
        listener.accept.return_value = (stream, ("controlled", 0))
        return listener, stream

    def test_console_environment_forwards_present_guard_values_only(self):
        with mock.patch.dict(
            os.environ,
            {"GITHUB_ACTIONS": "provided", "UNRELATED": "secret"},
            clear=True,
        ):
            environment = driver.console_environment()
        self.assertEqual(environment["GITHUB_ACTIONS"], "provided")
        self.assertNotIn("SC_RUNTIME_EPHEMERAL_CI", environment)
        self.assertNotIn("RUNNER_ENVIRONMENT", environment)
        self.assertNotIn("UNRELATED", environment)

    def test_failed_build_diagnostics_include_rendered_compiler_messages(self):
        output = (
            "not json\n"
            '{"reason":"compiler-artifact","executable":"app.exe"}\n'
            '{"reason":"compiler-message","message":{"rendered":"error: bad type\\n"}}\n'
            '{"reason":"compiler-message","message":{"rendered":null}}\n'
        )
        self.assertEqual(driver.compiler_diagnostics(output), "error: bad type\n")

    def test_cleanup_notice_is_the_completion_signal(self):
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            listener.settimeout(driver.WAIT)
            reader, writer = socket.socketpair()
            with (
                reader,
                writer,
                socket.create_connection(
                    listener.getsockname(), timeout=driver.WAIT
                ) as sender,
            ):
                sender.sendall(b'{"event":"cleanup"}\n')
                stream, notice = driver.message(listener, "cleanup", (reader, Future()))
                self.assertEqual(notice, {"event": "cleanup"})
                driver.release(stream)
                with sender.makefile("rb") as releases:
                    self.assertEqual(releases.readline(), b"release\n")

    def test_eof_before_notice_names_the_pending_event(self):
        listener, stream = self.listener(io.BytesIO())
        with self.assertRaisesRegex(AssertionError, "cleanup.*EOF"):
            driver.message(listener, "cleanup")
        stream.close.assert_called_once()

    def test_accept_guard_names_the_pending_connection(self):
        listener = mock.Mock()
        listener.accept.side_effect = TimeoutError("controlled guard expiry")
        with self.assertRaisesRegex(AssertionError, "HANG.*cleanup connection"):
            driver.message(listener, "cleanup")

    def test_read_guard_names_the_pending_message(self):
        class ExpiredNotice(io.BytesIO):
            def readline(self, *_args):
                raise TimeoutError("controlled guard expiry")

        listener, stream = self.listener(ExpiredNotice())
        with self.assertRaisesRegex(AssertionError, "HANG.*cleanup message"):
            driver.message(listener, "cleanup")
        stream.close.assert_called_once()

    def test_worker_guard_retains_captured_diagnostics(self):
        expired = subprocess.TimeoutExpired(
            "controlled", 3600, output=b"child output", stderr=b"child error"
        )
        stdout, stderr = io.StringIO(), io.StringIO()
        with (
            mock.patch.object(driver.sys, "stdout", stdout),
            mock.patch.object(driver.sys, "stderr", stderr),
        ):
            with self.assertRaisesRegex(AssertionError, "HANG.*worker.*3600"):
                driver.guarded("worker completion", mock.Mock(side_effect=expired))
        self.assertEqual(stdout.getvalue(), "child output")
        self.assertEqual(stderr.getvalue(), "child error")

    def test_worker_clears_inherited_ignore_before_spawning_children(self):
        ignored, children = True, []
        kernel = mock.Mock()

        def set_handler(handler, ignore):
            nonlocal ignored
            self.assertIsNone(handler)
            ignored = bool(ignore)
            return 1

        def scenario(*args):
            self.assertFalse(ignored, "console child would inherit ignored Ctrl-C")
            children.append(args)

        kernel.SetConsoleCtrlHandler.side_effect = set_handler
        with (
            mock.patch.object(
                driver.ctypes, "WinDLL", return_value=kernel, create=True
            ),
            mock.patch.object(driver, "scenario", side_effect=scenario),
        ):
            driver.worker("controlled")
        self.assertEqual(len(children), 6)

    def early_exit(self, during_receive):
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            listener.settimeout(driver.WAIT)
            reader, writer = socket.socketpair()
            with reader, writer:
                child = subprocess.Popen(
                    [
                        sys.executable,
                        "-c",
                        "import sys; assert sys.stdin.buffer.read(1)==b'x'; raise SystemExit(7)",
                    ],
                    stdin=subprocess.PIPE,
                    env=driver.owner_module().tool_environment(),
                )
                completion = Future()
                observer = threading.Thread(
                    target=driver.observe_exit, args=(child, writer, completion)
                )
                original_select = driver.select.select

                def release_child(*args):
                    child.stdin.write(b"x")
                    child.stdin.flush()
                    child.stdin.close()
                    return original_select(*args)

                try:
                    if not during_receive:
                        child.stdin.write(b"x")
                        child.stdin.flush()
                        child.stdin.close()
                        self.assertEqual(child.wait(timeout=driver.WAIT), 7)
                    observer.start()
                    with mock.patch.object(
                        driver.select,
                        "select",
                        side_effect=(
                            release_child if during_receive else original_select
                        ),
                    ):
                        with self.assertRaisesRegex(
                            AssertionError,
                            "child exited with 7 before cleanup connection.*EOF",
                        ):
                            driver.message(listener, "cleanup", (reader, completion))
                    self.assertEqual(completion.result(timeout=driver.WAIT), 7)
                finally:
                    if child.poll() is None:
                        child.kill()
                    child.wait(timeout=driver.WAIT)
                    if not child.stdin.closed:
                        child.stdin.close()
                    if observer.ident is not None:
                        observer.join(timeout=driver.WAIT)
                        self.assertFalse(
                            observer.is_alive(),
                            "HANG reclaiming controlled exit observer",
                        )

    def test_child_exit_before_receive_wakes_cleanup_as_eof(self):
        self.early_exit(False)

    def test_child_exit_when_receive_starts_wakes_cleanup_as_eof(self):
        self.early_exit(True)

    def test_observer_guard_is_not_reported_as_a_child_exit(self):
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            listener.settimeout(driver.WAIT)
            reader, writer = socket.socketpair()
            with reader, writer:
                child = mock.Mock()
                child.wait.side_effect = subprocess.TimeoutExpired(
                    "controlled", driver.WAIT
                )
                completion = Future()
                driver.observe_exit(child, writer, completion)
                with self.assertRaisesRegex(
                    AssertionError, "HANG.*cleanup child-exit observation"
                ):
                    driver.message(listener, "cleanup", (reader, completion))
