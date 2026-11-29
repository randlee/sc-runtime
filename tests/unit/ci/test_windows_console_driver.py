"""Controlled witnesses for the native console driver's message decisions."""
import importlib.util
import io
from pathlib import Path
import socket
import subprocess
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location(
    "windows_console_driver", ROOT / "crates/sc-runtime/tests/windows_console_driver.py")
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)


class ConsoleMessageTests(unittest.TestCase):
    def listener(self, notices):
        stream = mock.Mock()
        stream.makefile.return_value = notices
        listener = mock.Mock()
        listener.accept.return_value = (stream, ("controlled", 0))
        return listener, stream

    def test_cleanup_notice_is_the_completion_signal(self):
        receiver, sender = socket.socketpair()
        with receiver, sender:
            sender.settimeout(driver.WAIT)
            sender.sendall(b'{"event":"cleanup"}\n')
            listener = mock.Mock()
            listener.accept.return_value = (receiver, ("controlled", 0))
            stream, notice = driver.message(listener, "cleanup")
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
        expired = subprocess.TimeoutExpired("controlled", 3600, output=b"child output", stderr=b"child error")
        stdout, stderr = io.StringIO(), io.StringIO()
        with mock.patch.object(driver.sys, "stdout", stdout), \
             mock.patch.object(driver.sys, "stderr", stderr):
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
        with mock.patch.object(driver.ctypes, "WinDLL", return_value=kernel, create=True), \
             mock.patch.object(driver, "scenario", side_effect=scenario):
            driver.worker("controlled")
        self.assertEqual(len(children), 6)
