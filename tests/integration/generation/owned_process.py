"""Test command owner: process groups on Unix, taskkill trees on Windows.

Nested owners use the enclosing group. On Windows, taskkill cannot guarantee
cleanup of descendants after their root has already exited; the returned
``cleanup`` marker makes that limitation observable.
"""

from enum import Enum
import os
import signal
import subprocess
import tempfile

_MARKER = "SC_RUNTIME_TEST_OWNED_SESSION"
_REAP_GUARD = 300  # Failure-only guard for a child or taskkill that will not exit.


class Cleanup(Enum):
    """What the runner can say about cleanup after the command exits."""
    GROUP_SIGNALLED = "group_signalled"
    OUTER_OWNER = "outer_owner"
    WINDOWS_POST_EXIT_UNCONFIRMED = "windows_post_exit_unconfirmed"


class OwnedResult(subprocess.CompletedProcess):
    """A completed command and its platform-specific cleanup status."""
    def __init__(self, args, returncode, stdout, stderr, cleanup: Cleanup):
        super().__init__(args, returncode, stdout, stderr)
        self.cleanup = cleanup


def _wait(process, timeout):
    return process.wait(timeout=timeout)


def _kill(process, nested):
    if nested:
        if process.poll() is None:
            process.kill()
        return
    if os.name == "nt":
        result = subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"],
                                capture_output=True, timeout=_REAP_GUARD)
        if result.returncode and process.poll() is None:
            process.kill()
            raise RuntimeError(f"taskkill failed for pid {process.pid}: {result.stderr!r}")
    else:
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass


def _reap(process):
    try:
        return process.wait(timeout=_REAP_GUARD)
    except subprocess.TimeoutExpired as error:
        raise RuntimeError(f"HANG reaping owned pid {process.pid}") from error


def run(args, *, timeout, cwd=None, env=None, stdin=None, text=False, capture_output=False, check=False):
    """Run a command in one owned group; time bounds report failure only."""
    child_env = dict(os.environ if env is None else env)
    nested = bool(os.environ.get(_MARKER))
    child_env[_MARKER] = "1"
    guard = _REAP_GUARD if timeout is None else timeout
    options = {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if os.name == "nt" and not nested else {}
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        process = subprocess.Popen(args, cwd=cwd, env=child_env, stdin=stdin,
                                   stdout=out if capture_output else None,
                                   stderr=err if capture_output else None,
                                   start_new_session=os.name != "nt" and not nested, **options)
        expired = False
        try:
            try:
                _wait(process, guard)
            except subprocess.TimeoutExpired:
                expired = True
            finally:
                if not nested or process.poll() is None:
                    _kill(process, nested)
                _reap(process)
        except BaseException:
            if process.poll() is None:
                process.kill()
                _reap(process)
            raise
        stdout = stderr = None
        if capture_output:
            out.seek(0)
            err.seek(0)
            stdout, stderr = out.read(), err.read()
            if text:
                stdout = stdout.decode(errors="replace").replace("\r\n", "\n")
                stderr = stderr.decode(errors="replace").replace("\r\n", "\n")
        if expired:
            raise subprocess.TimeoutExpired(args, guard, output=stdout, stderr=stderr)
        cleanup = (Cleanup.OUTER_OWNER if nested else
                   Cleanup.WINDOWS_POST_EXIT_UNCONFIRMED if os.name == "nt" else
                   Cleanup.GROUP_SIGNALLED)
        result = OwnedResult(args, process.returncode, stdout, stderr, cleanup)
        if check:
            result.check_returncode()
        return result
