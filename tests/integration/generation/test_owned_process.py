"""Fault witnesses for owned test subprocess trees; no daemon is involved."""

import json
import io
import os
import queue
import select
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock
from pathlib import Path

try:
    from tests.integration.generation import owned_process
except ModuleNotFoundError:
    import owned_process

run = owned_process.run


class ExitObserver:
    def __init__(self, pid):
        self.pid = pid
        if os.name == "nt":
            import ctypes
            from ctypes import wintypes
            self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
            self.kernel.OpenProcess.restype = wintypes.HANDLE
            self.kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
            self.kernel.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
            self.kernel.CloseHandle.argtypes = [wintypes.HANDLE]
            self.handle = self.kernel.OpenProcess(0x100000, False, pid)
            if not self.handle:
                raise ctypes.WinError(ctypes.get_last_error())
        elif sys.platform == "darwin":
            self.handle = select.kqueue()
            event = select.kevent(pid, filter=select.KQ_FILTER_PROC,
                                  flags=select.KQ_EV_ADD | select.KQ_EV_ONESHOT,
                                  fflags=select.KQ_NOTE_EXIT)
            self.handle.control([event], 0, 0)
        elif sys.platform.startswith("linux") and hasattr(os, "pidfd_open"):
            self.handle = os.pidfd_open(pid)
        else:
            raise RuntimeError("owned witness process-exit notifications unavailable")

    def wait(self, guard=300):
        if os.name == "nt":
            result = self.kernel.WaitForSingleObject(self.handle, int(guard * 1000))
            if result != 0:
                raise AssertionError(f"HANG or failure waiting for process {self.pid}: {result}")
        elif sys.platform == "darwin":
            if not self.handle.control(None, 1, guard):
                raise AssertionError(f"HANG waiting for process {self.pid}")
        elif not select.select([self.handle], [], [], guard)[0]:
            raise AssertionError(f"HANG waiting for process {self.pid}")

    def close(self):
        if os.name == "nt":
            self.kernel.CloseHandle(self.handle)
        elif sys.platform == "darwin":
            self.handle.close()
        else:
            os.close(self.handle)


class OwnedProcessTests(unittest.TestCase):
    def test_stale_enumerator_confirms_vanished_identity_without_busy_polling(self):
        with mock.patch.object(owned_process, "_native_session_processes", return_value=[(22, "R")]) as listing, \
             mock.patch.object(owned_process.os, "getsid", side_effect=ProcessLookupError(), create=True), \
             mock.patch.object(owned_process.os, "killpg", create=True):
            owned_process._stop_owned_session(11, _now=lambda: 0)
        self.assertLessEqual(listing.call_count, 3)

    def test_reused_pid_is_observed_before_stale_identity_is_discarded(self):
        events = mock.Mock()
        events.control.side_effect = [[], [object()]]
        with mock.patch.object(owned_process, "_native_session_processes",
                               side_effect=[[(22, "R")], [(22, "R")], [], []]), \
             mock.patch.object(owned_process.os, "getsid", side_effect=[ProcessLookupError(), 11], create=True), \
             mock.patch.object(owned_process.os, "killpg", create=True), \
             mock.patch.object(owned_process.os, "kill", create=True) as kill, \
             mock.patch.object(owned_process.sys, "platform", "darwin"), \
             mock.patch.object(owned_process.select, "kqueue", return_value=events, create=True), \
             mock.patch.object(owned_process.select, "kevent", return_value=object(), create=True), \
             mock.patch.multiple(owned_process.select, KQ_FILTER_PROC=1, KQ_EV_ADD=2,
                                 KQ_EV_ONESHOT=4, KQ_NOTE_EXIT=8, create=True):
            owned_process._stop_owned_session(11, _now=lambda: 0)
        kill.assert_called_once_with(22, signal.SIGKILL)
        self.assertEqual(events.control.call_count, 2)

    def test_linux_cleanup_signals_the_retained_process_identity(self):
        with mock.patch.object(owned_process, "_native_session_processes",
                               side_effect=[[(22, "R")], [], []]), \
             mock.patch.object(owned_process.sys, "platform", "linux"), \
             mock.patch.object(owned_process.os, "getsid", return_value=11, create=True), \
             mock.patch.object(owned_process.os, "killpg", create=True), \
             mock.patch.object(owned_process.os, "pidfd_open", return_value=42, create=True), \
             mock.patch.object(owned_process.os, "close") as close, \
             mock.patch.object(owned_process.signal, "pidfd_send_signal", create=True) as send, \
             mock.patch.object(owned_process.select, "select", return_value=([42], [], [])):
            owned_process._stop_owned_session(11, _now=lambda: 0)
        send.assert_called_once_with(42, signal.SIGKILL)
        close.assert_called_once_with(42)

    def test_forwarding_preserves_live_writer_offset(self):
        with tempfile.TemporaryFile() as captured:
            os.write(captured.fileno(), b"original")
            writer_fd = os.dup(captured.fileno())
            release, written = threading.Event(), threading.Event()
            def write_later():
                if release.wait(300):
                    os.write(writer_fd, b"-later")
                    written.set()
                os.close(writer_fd)
            writer = threading.Thread(target=write_later)
            writer.start()
            def let_writer_finish():
                release.set()
                self.assertTrue(written.wait(300), "HANG waiting for live writer")
            class Source:
                def fileno(self):
                    let_writer_finish()
                    return captured.fileno()
                def seek(self, offset):
                    result = captured.seek(offset)
                    let_writer_finish()
                    return result
                def read(self, size):
                    return captured.read(size)
            output = io.StringIO()
            try:
                owned_process._forward_captured_output(Source(), output, 64)
                self.assertEqual(output.getvalue(), "original-later")
                self.assertEqual(owned_process._capture_snapshot(captured, 64), b"original-later")
            finally:
                release.set()
                writer.join(300)
                self.assertFalse(writer.is_alive(), "HANG reclaiming live writer")

    @unittest.skipIf(os.name == "nt", "Unix session liveness witness")
    def test_owner_sigkill_reclaims_ready_session(self):
        target = ("import os,threading; "
                  "print('READY', os.getpid(), os.getsid(0), flush=True); "
                  "threading.Event().wait()")
        driver = ("import subprocess,sys; from tests.integration.generation.owned_process import run; "
                  "run([sys.executable,'-c',sys.argv[1]], timeout=None, stdin=subprocess.DEVNULL)")
        owner = subprocess.Popen([sys.executable, "-c", driver, target],
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                 start_new_session=True, cwd=Path(__file__).resolve().parents[3])
        session = None
        output = bytearray()
        try:
            deadline = time.monotonic() + 300  # Failure-only HANG guard.
            while b"\n" not in output:
                readable, _, _ = select.select([owner.stdout], [], [], max(0, deadline - time.monotonic()))
                if not readable:
                    self.fail(f"HANG before owner readiness; output: {bytes(output)!r}")
                chunk = os.read(owner.stdout.fileno(), 4096)
                if not chunk:
                    self.fail(f"EOF before owner readiness; output: {bytes(output)!r}")
                output.extend(chunk)
            marker, pid, session = output.splitlines()[0].decode().split()
            self.assertEqual(marker, "READY", bytes(output))
            pid, session = int(pid), int(session)
            owner.kill()
            owner.wait(timeout=300)
            while True:
                readable, _, _ = select.select([owner.stdout], [], [], max(0, deadline - time.monotonic()))
                if not readable:
                    self.fail(f"HANG reclaiming orphan session {session}; output: {bytes(output)!r}")
                chunk = os.read(owner.stdout.fileno(), 4096)
                if not chunk:
                    break
                output.extend(chunk)
                if b"Traceback" in output:
                    self.fail(f"watchdog failed: {bytes(output)!r}")
            self.assertFalse(any(item == pid and not state.startswith("Z")
                                 for item, state in owned_process._native_session_processes(session)), bytes(output))
        finally:
            if owner.poll() is None:
                owner.kill()
                owner.wait(timeout=300)
            if session is not None:
                self.reclaim_witness_session(session)
            owner.stdout.close()

    @unittest.skipIf(os.name == "nt", "Unix launcher signal witness")
    def test_dead_launcher_is_detected_and_reports_output(self):
        code = ("import os,signal,sys,threading; "
                "print('launcher-ready', flush=True); "
                "os.kill(os.getppid(), signal.SIGKILL); threading.Event().wait()")
        with self.assertRaisesRegex(RuntimeError, "owned launcher exited.*launcher-ready"):
            run([sys.executable, "-c", code], timeout=300,
                stdin=subprocess.DEVNULL, capture_output=True, text=True)

    def test_nested_owner_setup_failure_reaps_launcher_without_killing_caller(self):
        launch = subprocess.Popen
        children = []

        def spawn(*args, **kwargs):
            if children and os.name != "nt":
                raise OSError("injected owner setup failure")
            child = launch(*args, **kwargs)
            children.append(child)
            return child

        with mock.patch.object(owned_process, "_is_nested", return_value=True), \
             mock.patch.object(owned_process.subprocess, "Popen", side_effect=spawn), \
             mock.patch.object(owned_process.os, "killpg", side_effect=AssertionError("killed caller"), create=True), \
             mock.patch.object(owned_process, "_windows_job", side_effect=OSError("injected owner setup failure")):
            with self.assertRaisesRegex(OSError, "injected owner setup failure"):
                run([sys.executable, "-c", "pass"], timeout=300, stdin=subprocess.DEVNULL)
        self.assertEqual(len(children), 1)
        self.assertIsNotNone(children[0].poll(), "launcher was not reaped")


    def test_unbounded_command_retains_output_and_exit_status(self):
        driver = ("import json,subprocess,sys\nsys.stdin.buffer.read(1)\n"
                  "from tests.integration.generation import owned_process as owner\n"
                  "a=owner.run([sys.executable,'-c',\"print('owned completion')\"],timeout=None,stdin=subprocess.DEVNULL,capture_output=True,text=True)\n"
                  "try:\n owner.run([sys.executable,'-c','raise SystemExit(7)'],timeout=None,stdin=subprocess.DEVNULL,capture_output=True,text=True,check=True)\n"
                  "except subprocess.CalledProcessError as error:\n code=error.returncode\n"
                  "else:\n raise AssertionError('nonzero exit was accepted')\n"
                  "print(json.dumps([a.returncode,a.stdout,code]))\n")
        with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
            child = subprocess.Popen([sys.executable, "-c", driver], stdin=subprocess.PIPE,
                                     stdout=out, stderr=err, start_new_session=os.name != "nt")
            job = owned_process._windows_job(child) if os.name == "nt" else None
            try:
                child.stdin.write(b"1")
                child.stdin.close()
                code = owned_process._wait_process(child, "no-deadline witness")
            finally:
                if job is not None:
                    kernel, handle, identities, port = job
                    try:
                        owned_process._terminate_windows_job(kernel, handle, identities, port)
                    finally:
                        for identity in identities.values():
                            kernel.CloseHandle(identity)
                        kernel.CloseHandle(port)
                        kernel.CloseHandle(handle)
            out.seek(0)
            err.seek(0)
            stdout, stderr = out.read().decode(), err.read().decode()
            self.assertEqual(code, 0, stdout + stderr)
            self.assertEqual(json.loads(stdout), [0, "owned completion\n", 7])

    def test_no_deadline_requires_devnull(self):
        with self.assertRaisesRegex(ValueError, "require DEVNULL"):
            run([sys.executable, "-c", "pass"], timeout=None, stdin=None)

    def test_unbounded_launcher_refuses_start_when_parent_gate_closes(self):
        with tempfile.TemporaryDirectory(prefix="owned-gate-") as temp:
            root = Path(temp)
            target = root / "target-ran"
            listener = socket.socket()
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)
            port = listener.getsockname()[1]
            expired = threading.Event()
            def observe():
                connection, _ = listener.accept()
                with connection:
                    if connection.recv(1) == b"R":
                        expired.set()
            observer = threading.Thread(target=observe)
            observer.start()
            config = root / "command.json"
            config.write_text(json.dumps({
                "args": [sys.executable, "-c", "import pathlib,socket,sys; pathlib.Path(sys.argv[1]).touch(); socket.create_connection(('127.0.0.1',int(sys.argv[2]))).sendall(b'R')", str(target), str(port)],
                "start": str(root / "start"), "status": str(root / "status"), "stdin_gate": True,
            }))
            try:
                result = run([sys.executable, str(Path(owned_process.__file__)), "--launch", str(config)],
                             timeout=300, stdin=subprocess.DEVNULL, capture_output=True, _expiry=expired)
            finally:
                if not expired.is_set():
                    with socket.create_connection(("127.0.0.1", port)) as cancel:
                        cancel.sendall(b"C")
                observer.join(300)
                listener.close()
                self.assertFalse(observer.is_alive(), "HANG reclaiming gate observer")
            self.assertEqual(result.returncode, 1)
            self.assertFalse(target.exists())

    def test_empty_membership_does_not_complete_unsignaled_retained_identity(self):
        self.assertFalse(owned_process._windows_physical_complete(0, [0, 258]))
        self.assertFalse(owned_process._windows_physical_complete(1, [0]))
        self.assertTrue(owned_process._windows_physical_complete(0, [0, 0]))

    def test_windows_cleanup_uses_job_exit_and_process_signal_events(self):
        import ctypes
        from ctypes import wintypes
        class Function:
            def __init__(self, call):
                self.call = call
            def __call__(self, *args):
                return self.call(*args)
        messages = iter((6, 4))
        calls = []
        def completion(_port, message, _key, _value, _guard):
            value = next(messages)
            ctypes.cast(message, ctypes.POINTER(wintypes.DWORD)).contents.value = value
            calls.append(value)
            return True
        kernel = type("Kernel", (), {})()
        kernel.TerminateJobObject = Function(lambda *_: True)
        kernel.GetQueuedCompletionStatus = Function(completion)
        kernel.WaitForSingleObject = Function(lambda handle, _guard: 0 if handle == 44 else 0xFFFFFFFF)
        with mock.patch.object(owned_process, "_retain_windows_identities"):
            owned_process._terminate_windows_job(kernel, 1, {123: 44}, 2, _now=lambda: 0)
        self.assertEqual(calls, [6, 4])

    @unittest.skipIf(os.name == "nt", "Unix session inspection only")
    def test_native_only_preflight_does_not_spawn_ps(self):
        with mock.patch.object(owned_process.subprocess, "run", side_effect=AssertionError("unexpected ps")):
            owned_process._check_session_inspection(native_only=True)

    @unittest.skipIf(os.name == "nt", "Unix session inspection only")
    def test_native_only_cleanup_never_spawns_ps(self):
        with mock.patch.object(owned_process.os, "killpg"), \
             mock.patch.object(owned_process.subprocess, "run", side_effect=AssertionError("unexpected ps")), \
             mock.patch.object(owned_process, "_native_session_processes", return_value=[(77, "R")]) as native:
            owned_process._stop_owned_session(77, native_only=True)
        native.assert_called_with(77)

    @unittest.skipIf(os.name == "nt", "Unix session inspection only")
    def test_unavailable_session_inspection_refuses_before_launch(self):
        with mock.patch.object(owned_process, "_is_nested", return_value=False), \
             mock.patch.object(owned_process, "_native_session_processes", side_effect=PermissionError("inspection denied")), \
             mock.patch.object(owned_process.subprocess, "Popen") as launch:
            with self.assertRaisesRegex(RuntimeError, "Unix session inspection unavailable"):
                run([sys.executable, "-c", "pass"], timeout=5)
            launch.assert_not_called()

    @unittest.skipIf(os.name == "nt", "Unix session inspection only")
    def test_unavailable_native_inspection_refuses_before_launch(self):
        with mock.patch.object(owned_process, "_is_nested", return_value=False), \
             mock.patch.object(owned_process, "_native_session_processes", side_effect=OSError("native unavailable")), \
             mock.patch.object(owned_process.subprocess, "Popen") as launch:
            with self.assertRaisesRegex(RuntimeError, "Unix session inspection unavailable"):
                run([sys.executable, "-c", "pass"], timeout=5)
            launch.assert_not_called()

    def test_linux_native_inspection_reads_session_and_physical_state(self):
        def entry(pid, stat):
            item = mock.MagicMock()
            item.name = str(pid)
            if isinstance(stat, Exception):
                (item / "stat").read_text.side_effect = stat
            else:
                (item / "stat").read_text.return_value = stat
            return item

        entries = [entry(123, "123 (name with ) parentheses) S 1 123 77 0"),
                   entry(124, "124 (dead) Z 1 124 77 0"),
                   entry(125, "125 (other) R 1 125 78 0"),
                   entry(126, FileNotFoundError())]
        with mock.patch.object(owned_process.sys, "platform", "linux"), \
             mock.patch.object(owned_process, "Path") as proc:
            proc.return_value.iterdir.return_value = entries
            self.assertEqual(owned_process._native_session_processes(77), [(123, "S"), (124, "Z")])

    def reclaim_witness_session(self, session):
        owned_process._stop_owned_session(session, leader_exited=True)

    @unittest.skipIf(os.name == "nt", "Unix session inspection only")
    def test_postlaunch_native_inspection_failure_reaps_other_group(self):
        for failure in (OSError("native inspection failed"), PermissionError("native inspection denied"),
                        [(123,)], ValueError("malformed native inspection")):
            with self.subTest(failure=failure):
                self.witness("success", new_group=True, inspection_failure=failure)

    def witness(self, failure, new_group=False, runner=run, nested=False, capture=False,
                inspection_failure=None):
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        port = listener.getsockname()[1]
        observed = queue.Queue()
        expiry = threading.Event()
        def observe():
            observers = []
            try:
                connection, _ = listener.accept()
                with connection:
                    stream = connection.makefile("rb")
                    line = stream.readline()
                    if line == b"CANCEL\n":
                        observed.put(([], None))
                        return
                    pids = json.loads(line)
                    observers = [ExitObserver(pid) for pid in pids]
                    observed.put((observers, None))
                    connection.sendall(b"1")
                    if not failure and not nested:
                        expiry.set()
            except BaseException as error:
                for observer in observers:
                    observer.close()
                observed.put(([], error))
                expiry.set()
        watcher = threading.Thread(target=observe)
        watcher.start()
        code = (
            "import json,os,socket,subprocess,sys,threading\n"
            + ("if os.name != 'nt': assert str(os.getsid(0))==os.environ['SC_RUNTIME_TEST_OWNED_SESSION']\n" if nested else "")
            + ("print('nested captured stdout',flush=True); print('nested captured stderr',file=sys.stderr,flush=True)\n" if capture else "")
            +
            "child_code=\"import os,sys,threading; print(os.getpid(),flush=True); threading.Event().wait()\"\n"
            "options={}\n"
            "if sys.argv[2]=='1':\n"
            " if os.name=='nt': options['creationflags']=subprocess.CREATE_NEW_PROCESS_GROUP\n"
            " else: options['process_group']=0\n"
            "child=subprocess.Popen([sys.executable,'-c',child_code],stdout=subprocess.PIPE,text=True,**options)\n"
            "descendant=int(child.stdout.readline())\n"
            "with socket.create_connection(('127.0.0.1',int(sys.argv[1]))) as connection:\n"
            " connection.sendall((json.dumps([os.getpid(),descendant])+'\\n').encode()); assert connection.recv(1)==b'1'\n"
            + ("socket.create_connection(('127.0.0.1',int(sys.argv[3]))).close()\n" if nested and not failure else "")
            + ("raise SystemExit(0)\n" if failure == "success" else
               "raise SystemExit(7)\n" if failure else "threading.Event().wait()\n")
        )
        try:
            args = [sys.executable, "-c", code, str(port), "1" if new_group else "0"]
            if nested:
                wrapper = (
                    "import os,socket,subprocess,sys,threading\n"
                    "from tests.integration.generation.owned_process import run\n"
                    "if sys.argv[4]=='1' and os.name != 'nt': os.setpgid(0,0)\n"
                    "listener=socket.socket(); listener.bind(('127.0.0.1',0)); listener.listen(1)\n"
                    "expiry=threading.Event()\n"
                    "def wait():\n listener.accept()[0].close(); expiry.set()\n"
                    "threading.Thread(target=wait,daemon=True).start()\n"
                    "try:\n run([sys.executable,'-c',sys.argv[1],sys.argv[2],sys.argv[3],str(listener.getsockname()[1])],"
                    f"timeout=300,stdin=subprocess.DEVNULL,check=True,_expiry=expiry,capture_output={capture})\n"
                    "except (subprocess.CalledProcessError,subprocess.TimeoutExpired) as error:\n"
                    " if error.stdout: sys.stdout.buffer.write(error.stdout); sys.stdout.buffer.flush()\n"
                    " if error.stderr: sys.stderr.buffer.write(error.stderr); sys.stderr.buffer.flush()\n"
                    " raise\n"
                )
                args = [sys.executable, "-c", wrapper, code, str(port),
                        "1" if new_group else "0", "1" if new_group else "0"]
            if inspection_failure is not None:
                original = owned_process._native_session_processes
                calls = 0

                def inspect(session):
                    nonlocal calls
                    calls += 1
                    if calls == 2:
                        if isinstance(inspection_failure, BaseException):
                            raise inspection_failure
                        return inspection_failure
                    return original(session)

                with mock.patch.object(owned_process, "_native_session_processes", side_effect=inspect):
                    with self.assertRaisesRegex(RuntimeError, "owned cleanup failed"):
                        runner(args, timeout=300, check=True, capture_output=True)
                self.assertGreaterEqual(calls, 2)
            elif failure == "success":
                result = runner(args, timeout=300, check=True, capture_output=True, _expiry=expiry)
                self.assertEqual(result.returncode, 0)
            elif failure or nested:
                with self.assertRaises(subprocess.CalledProcessError) as caught:
                    runner(args, timeout=300, check=True, capture_output=True, _expiry=expiry)
                if capture:
                    self.assertIn(b"nested captured stdout", caught.exception.stdout)
                    self.assertIn(b"nested captured stderr", caught.exception.stderr)
            else:
                with self.assertRaises(owned_process.InjectedExpiry):
                    runner(args, timeout=300, check=True, capture_output=True, _expiry=expiry)
            observers, error = observed.get(timeout=300)
            if error:
                raise error
            self.assertEqual(len(observers), 2, "witness did not acknowledge both processes")
            try:
                for observer in observers:
                    observer.wait(0)
            finally:
                for observer in observers:
                    observer.close()
        finally:
            if watcher.is_alive():
                try:
                    with socket.create_connection(("127.0.0.1", port)) as cancel:
                        cancel.sendall(b"CANCEL\n")
                except OSError:
                    pass
            watcher.join(300)
            listener.close()
            self.assertFalse(watcher.is_alive(), "HANG reclaiming readiness observer")

    def test_success_cleans_ready_descendant(self):
        self.witness("success")

    def test_timeout_cleans_ready_descendant(self):
        self.witness(False)

    def test_failure_cleans_ready_descendant(self):
        self.witness(True)

    def test_timeout_cleans_descendant_in_new_process_group(self):
        self.witness(False, new_group=True)

    def test_failure_cleans_descendant_in_new_process_group(self):
        self.witness(True, new_group=True)

    def test_nested_timeout_aborts_enclosing_tree(self):
        self.witness(False, nested=True)

    def test_nested_failure_aborts_ready_descendant(self):
        self.witness(True, nested=True)

    @unittest.skipIf(os.name == "nt", "Unix session identity only")
    def test_nested_detection_uses_session_in_distinct_process_group(self):
        with mock.patch.dict(os.environ, {owned_process._MARKER: "71"}), \
             mock.patch.object(owned_process.os, "getsid", return_value=71), \
             mock.patch.object(owned_process.os, "getpgrp", return_value=99):
            self.assertTrue(owned_process._is_nested())

    @unittest.skipIf(os.name == "nt", "Unix session identity only")
    def test_nested_other_group_keeps_owned_session_and_reaps_descendant(self):
        self.witness(True, new_group=True, nested=True)

    def test_success_preserves_output(self):
        result = run([sys.executable, "-c", "print('ok')"], timeout=300, check=True, capture_output=True, text=True)
        self.assertEqual(result.stdout.strip(), "ok")

    def test_nested_capture_survives_failure_and_causal_expiry(self):
        for failure in (True, False):
            with self.subTest(failure=failure):
                self.witness(failure, nested=True, capture=True)


if __name__ == "__main__":
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(OwnedProcessTests)
    if suite.countTestCases() < 7:
        raise SystemExit("owned-process witness suite is incomplete")
    sys.exit(0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1)
