"""Pinned Unix test launcher; cleanup reuses the canonical session inspector."""

import json
import os
from pathlib import Path
import select
import signal
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[4]))
from tests.integration.generation.owned_process import _check_session_inspection, _launch, _native_session_processes, _stop_owned_session


def stop_event(session, *, leader_exited=False):
    """Reclaim a pinned session, observing each descendant's actual exit."""
    deadline = time.monotonic() + 300  # Failure-only HANG backstop.
    def abort(_signum, _frame):
        raise TimeoutError("HANG: session inspector was interrupted")
    previous = signal.signal(signal.SIGTERM, abort)
    try:
        if not leader_exited:
            os.killpg(session, signal.SIGSTOP)
        while True:
            live = [pid for pid, state in _native_session_processes(session)
                    if pid != session and not state.startswith("Z")]
            if not live:
                return
            for pid in live:
                try:
                    if os.getsid(pid) != session:
                        continue
                except ProcessLookupError:
                    continue
                if sys.platform == "darwin":
                    queue = select.kqueue()
                    try:
                        try:
                            event = select.kevent(pid, filter=select.KQ_FILTER_PROC,
                                                 flags=select.KQ_EV_ADD | select.KQ_EV_ONESHOT,
                                                 fflags=select.KQ_NOTE_EXIT)
                            queue.control([event], 0, 0)
                            os.kill(pid, signal.SIGKILL)
                        except ProcessLookupError:
                            continue
                        if not queue.control(None, 1, max(0, deadline - time.monotonic())):
                            raise TimeoutError(f"HANG awaiting descendant {pid}; survivors: {live}")
                    finally:
                        queue.close()
                elif sys.platform.startswith("linux"):
                    try:
                        fd = os.pidfd_open(pid)
                    except ProcessLookupError:
                        continue
                    try:
                        try:
                            os.kill(pid, signal.SIGKILL)
                        except ProcessLookupError:
                            continue
                        if not select.select([fd], [], [], max(0, deadline - time.monotonic()))[0]:
                            raise TimeoutError(f"HANG awaiting descendant {pid}; survivors: {live}")
                    finally:
                        os.close(fd)
                else:
                    raise OSError("event-driven session cleanup supports Linux and macOS")
    finally:
        try:
            for pid, state in _native_session_processes(session):
                if pid != session and not state.startswith("Z"):
                    try:
                        if os.getsid(pid) == session:
                            os.kill(pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
        finally:
            if not leader_exited:
                try:
                    os.killpg(session, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            signal.signal(signal.SIGTERM, previous)


def launch(request_path):
    request_path = Path(request_path)
    request = json.loads(request_path.read_text())
    # Only the bridge owns this non-inheritable descriptor. Its EOF tells the
    # Rust owner that the launcher exited, even if descendants hold stdout.
    control_fd = os.dup(sys.stderr.fileno())
    os.set_inheritable(control_fd, False)
    with open(request["stderr_path"], "ab", buffering=0) as error_file:
        os.dup2(error_file.fileno(), sys.stderr.fileno())
    decode = lambda raw: os.fsdecode(bytes(raw))
    if request["cwd"] is not None:
        os.chdir(decode(request["cwd"]))
    for key, value in request["env"]:
        key = decode(key)
        if value is None:
            os.environ.pop(key, None)
        else:
            os.environ[key] = decode(value)
    root = request_path.parent
    try:
        _check_session_inspection(native_only=True) if request.get("native_preflight") else _check_session_inspection()
    except RuntimeError as error:
        print(str(error), file=sys.stderr)
        # Publish atomically: the Rust side polls for "status" and must never
        # read a partly written file.
        temporary = root / "status.tmp"
        temporary.write_text(json.dumps({"returncode": 127, "preflight_failure": True}))
        os.replace(temporary, root / "status")
        return 127
    config = root / "launcher.json"
    config.write_text(json.dumps({"args": [decode(raw) for raw in request["args"]],
                                  "start": str(root / "start"), "status": str(root / "status"),
                                  "notify_status": True}))
    # Rust already assigned the session before the launcher's first instruction.
    # _launch keeps that identity alive after command completion until cleanup.
    (root / "start").write_text("start")
    control = os.fdopen(control_fd, "w", buffering=1, closefd=False)
    control.write("SC_LAUNCH_READY\n")

    class StatusRouter:
        def __init__(self, output):
            self.output = output
            self.status_line = False

        def write(self, text):
            if text.startswith("SC_WITNESS_STATUS "):
                self.status_line = True
            stream = control if self.status_line else self.output
            result = stream.write(text)
            if self.status_line and text.endswith("\n"):
                self.status_line = False
            return result

        def flush(self):
            self.output.flush()
            control.flush()

    original_stdout = sys.stdout
    sys.stdout = StatusRouter(original_stdout)
    try:
        return _launch(config)
    finally:
        sys.stdout = original_stdout
        control.close()
        os.close(control_fd)


if __name__ == "__main__":
    if sys.argv[1] == "launch":
        sys.exit(launch(sys.argv[2]))
    if sys.argv[1] in ("stop", "stop-native"):
        _stop_owned_session(int(sys.argv[2]), native_only=sys.argv[1] == "stop-native")
        sys.exit(0)
    if sys.argv[1] in ("stop-event", "stop-dead"):
        stop_event(int(sys.argv[2]), leader_exited=sys.argv[1] == "stop-dead")
        sys.exit(0)
    sys.exit(2)
