"""Test command owner: process groups on Unix, taskkill trees on Windows.

Nested owners use the enclosing group. On Unix a descendant that calls setsid()
escapes the owned group and cannot be reclaimed by killpg; this accepted limit
also applies to nested owners. On Windows, taskkill cannot guarantee
cleanup of descendants after their root has already exited; the returned
``cleanup`` marker makes that limitation observable.
"""

from contextlib import ExitStack
from enum import Enum
import errno
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import threading

_MARKER = "SC_RUNTIME_TEST_OWNED_SESSION"
HANG_GUARD = 1800  # Failure-only guard for a child or taskkill that will not exit.
FAILURE_GUARD = HANG_GUARD  # Compatibility for existing test helpers.

# Tools used by generation tests need these explicit platform, toolchain and
# cache locations. In particular no ambient GIT_* or application flags pass.
_TOOL_ENV = (
    "PATH",
    "HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "SystemRoot",
    "WINDIR",
    "COMSPEC",
    "TMP",
    "TEMP",
    "TMPDIR",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "CARGO_HOME",
    "CARGO_BUILD_JOBS",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "CARGO_TARGET_DIR",
    "SC_RUNTIME_GENERATED_TARGET_DIR",
    "SC_RUNTIME_RELEASE",
    "SC_COMPOSE",
)


def tool_environment():
    """Declare the tool locations needed by a generated-project command."""
    environment = {key: os.environ[key] for key in _TOOL_ENV if key in os.environ}
    # cargo-generate requires an author even when the host has no USER.
    environment.update(USER="sc-runtime-test", USERNAME="sc-runtime-test")
    return environment


def generated_environment(environment=None):
    """Keep generated build output in one worktree-local, prunable target."""
    environment = tool_environment() if environment is None else dict(environment)
    target = Path(
        environment.get("SC_RUNTIME_GENERATED_TARGET_DIR")
        or Path(__file__).resolve().parents[3] / "target" / "generated"
    ).resolve()
    environment.update(
        SC_RUNTIME_GENERATED_TARGET_DIR=str(target), CARGO_TARGET_DIR=str(target)
    )
    return environment


def run_generated(args, *, env=None, **options):
    """Own generated command descendants and keep their build artifacts bounded."""
    return run(args, env=generated_environment(env), **options)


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
        result = subprocess.run(
            ["taskkill", "/PID", str(process.pid), "/T", "/F"],
            capture_output=True,
            timeout=FAILURE_GUARD,
            env=tool_environment(),
        )
        if result.returncode and process.poll() is None:
            process.kill()
            raise RuntimeError(
                f"taskkill failed for pid {process.pid}: {result.stderr!r}"
            )
    else:
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        except PermissionError as error:
            if error.errno != errno.EPERM:
                raise


def _reap(process, group=None):
    try:
        return process.wait(timeout=FAILURE_GUARD)
    except subprocess.TimeoutExpired as error:
        raise RuntimeError(
            f"HANG reaping owned leader pid {process.pid} in group {process.pid if group is None else group}"
        ) from error


def run(
    args,
    *,
    timeout,
    cwd=None,
    env=None,
    stdin=None,
    text=False,
    capture_output=False,
    check=False,
):
    """Run a command in one owned group; time bounds report failure only."""
    child_env = tool_environment() if env is None else dict(env)
    nested = bool(os.environ.get(_MARKER))
    child_env[_MARKER] = "1"
    guard = FAILURE_GUARD if timeout is None else timeout
    options = (
        {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP}
        if os.name == "nt" and not nested
        else {}
    )
    group = (
        "unavailable (outer Windows owner)"
        if nested and os.name == "nt"
        else os.getpgrp()
        if nested
        else None
    )
    expired = False
    with (
        tempfile.TemporaryFile() as out,
        tempfile.TemporaryFile() as err,
        ExitStack() as handlers,
    ):
        pending = []
        # Defer Python handlers until Popen has returned a child we can reclaim.
        if os.name == "posix" and threading.current_thread() is threading.main_thread():
            for number in (signal.SIGTERM, signal.SIGINT):
                original = signal.getsignal(number)
                if callable(original):
                    handlers.callback(signal.signal, number, original)
                    signal.signal(number, lambda number, _frame: pending.append(number))
        try:
            process = subprocess.Popen(
                args,
                cwd=cwd,
                env=child_env,
                stdin=stdin,
                stdout=out if capture_output else None,
                stderr=err if capture_output else None,
                start_new_session=os.name != "nt" and not nested,
                **options,
            )
        except BaseException:
            handlers.close()
            for number in pending:
                signal.raise_signal(number)
            raise
        try:
            try:
                handlers.close()
                for number in pending:
                    signal.raise_signal(number)
                _wait(process, guard)
            except subprocess.TimeoutExpired:
                expired = True
            finally:
                if not nested or process.poll() is None:
                    _kill(process, nested)
                _reap(process, group)
        except BaseException:
            if process.poll() is None:
                process.kill()
                _reap(process, group)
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
        cleanup = (
            Cleanup.OUTER_OWNER
            if nested
            else Cleanup.WINDOWS_POST_EXIT_UNCONFIRMED
            if os.name == "nt"
            else Cleanup.GROUP_SIGNALLED
        )
        result = OwnedResult(args, process.returncode, stdout, stderr, cleanup)
        if check:
            result.check_returncode()
        return result
