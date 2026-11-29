"""Bounded ownership for test command trees, including nested recipe wrappers."""

import errno
import json
import os
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path


_MARKER = "SC_RUNTIME_TEST_OWNED_SESSION"


def _is_nested():
    marker = os.environ.get(_MARKER)
    if not marker:
        return False
    if os.name != "nt":
        return marker == str(os.getsid(0))
    import ctypes
    from ctypes import wintypes
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.GetCurrentProcess.restype = wintypes.HANDLE
    kernel.IsProcessInJob.argtypes = [wintypes.HANDLE, wintypes.HANDLE, ctypes.POINTER(wintypes.BOOL)]
    in_job = wintypes.BOOL()
    return bool(marker == "job" and kernel.IsProcessInJob(kernel.GetCurrentProcess(), None, ctypes.byref(in_job)) and in_job.value)


def _windows_job(process):
    import ctypes
    from ctypes import wintypes

    class Basic(ctypes.Structure):
        _fields_ = [("PerProcessUserTimeLimit", ctypes.c_longlong), ("PerJobUserTimeLimit", ctypes.c_longlong),
                    ("LimitFlags", wintypes.DWORD), ("MinimumWorkingSetSize", ctypes.c_size_t),
                    ("MaximumWorkingSetSize", ctypes.c_size_t), ("ActiveProcessLimit", wintypes.DWORD),
                    ("Affinity", ctypes.c_size_t), ("PriorityClass", wintypes.DWORD), ("SchedulingClass", wintypes.DWORD)]

    class Io(ctypes.Structure):
        _fields_ = [(name, ctypes.c_ulonglong) for name in ("ReadOperationCount", "WriteOperationCount", "OtherOperationCount", "ReadTransferCount", "WriteTransferCount", "OtherTransferCount")]

    class Extended(ctypes.Structure):
        _fields_ = [("BasicLimitInformation", Basic), ("IoInfo", Io), ("ProcessMemoryLimit", ctypes.c_size_t),
                    ("JobMemoryLimit", ctypes.c_size_t), ("PeakProcessMemoryUsed", ctypes.c_size_t), ("PeakJobMemoryUsed", ctypes.c_size_t)]

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateJobObjectW.restype = wintypes.HANDLE
    kernel.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
    kernel.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    kernel.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    job = kernel.CreateJobObjectW(None, None)
    if not job:
        raise ctypes.WinError(ctypes.get_last_error())
    limits = Extended()
    limits.BasicLimitInformation.LimitFlags = 0x2000  # KILL_ON_JOB_CLOSE
    if not kernel.SetInformationJobObject(job, 9, ctypes.byref(limits), ctypes.sizeof(limits)) or not kernel.AssignProcessToJobObject(job, wintypes.HANDLE(int(process._handle))):
        error = ctypes.get_last_error()
        kernel.CloseHandle(job)
        raise ctypes.WinError(error)
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.IsProcessInJob.argtypes = [wintypes.HANDLE, wintypes.HANDLE, ctypes.POINTER(wintypes.BOOL)]
    kernel.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
    return kernel, job, {}


def _session_listing():
    return subprocess.run(["ps", "-axo", "pid=,stat="], capture_output=True,
                          text=True, check=True, timeout=2)



def _native_session_processes(session):
    """Enumerate a pinned session without depending on an inspector subprocess."""
    if sys.platform == "darwin":
        return _mac_session_processes(session)
    if sys.platform.startswith("linux"):
        result = []
        for entry in Path("/proc").iterdir():
            if not entry.name.isdecimal():
                continue
            try:
                fields = (entry / "stat").read_text().rsplit(")", 1)[1].split()
                if int(fields[3]) == session:
                    result.append((int(entry.name), fields[0]))
            except (FileNotFoundError, ProcessLookupError):
                pass
        return result
    raise OSError("native owned-session inspection supports Linux and macOS")


def _mac_session_processes(session):
    # Public libproc APIs: proc_bsdshortinfo is four uint32s, a 16-byte
    # command and eight uint32s (Darwin sys/proc_info.h). SZOMB is 5.
    import ctypes

    class ShortInfo(ctypes.Structure):
        _fields_ = [("pid", ctypes.c_uint32), ("ppid", ctypes.c_uint32),
                    ("pgid", ctypes.c_uint32), ("status", ctypes.c_uint32),
                    ("command", ctypes.c_char * 16), ("rest", ctypes.c_uint32 * 8)]

    lib = ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)
    lib.proc_listallpids.argtypes = [ctypes.c_void_p, ctypes.c_int]
    lib.proc_listallpids.restype = ctypes.c_int
    lib.proc_pidinfo.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_uint64,
                                ctypes.c_void_p, ctypes.c_int]
    lib.proc_pidinfo.restype = ctypes.c_int
    capacity = max(128, lib.proc_listallpids(None, 0) + 128)
    while True:
        pids = (ctypes.c_int * capacity)()
        count = lib.proc_listallpids(pids, ctypes.sizeof(pids))
        if count <= 0:
            raise OSError(ctypes.get_errno(), "native process enumeration failed")
        if count < capacity:
            break
        if capacity >= 65536:
            raise OSError("native process enumeration exceeded its bounded capacity")
        capacity = min(capacity * 2, 65536)
    result = []
    for pid in pids[:count]:
        try:
            if os.getsid(pid) != session:
                continue
        except (ProcessLookupError, PermissionError):
            continue
        info = ShortInfo()
        size = lib.proc_pidinfo(pid, 13, 0, ctypes.byref(info), ctypes.sizeof(info))
        if size != ctypes.sizeof(info):
            error = ctypes.get_errno()
            if error == errno.ESRCH:
                continue
            raise OSError(error, "native owned-process status unavailable")
        result.append((pid, "Z" if info.status == 5 else "R"))
    return result


def _check_session_inspection(*, native_only=False):
    try:
        own_pid = os.getpid()
        if not native_only:
            listing = _session_listing()
            if not any(line.split() and line.split()[0] == str(own_pid)
                       for line in listing.stdout.splitlines()):
                raise RuntimeError("ps did not list the current process")
        session = os.getsid(own_pid)
        if not any(pid == own_pid for pid, _state in _native_session_processes(session)):
            raise RuntimeError("native inspector did not list the current process")
    except (OSError, subprocess.SubprocessError, RuntimeError) as error:
        raise RuntimeError("owned command refused: Unix session inspection unavailable") from error


def _stop_owned_session(leader, *, native_only=False, leader_exited=False, exclude_pid=None):
    """Stop all ordinary process groups in our pinned Unix session."""
    inspection_error = None
    try:
        if not leader_exited:
            try:
                os.killpg(leader, signal.SIGSTOP)
            except ProcessLookupError:
                pass
        deadline = time.monotonic() + 10
        while True:
            processes = None
            if inspection_error is None and not native_only:
                try:
                    listing = _session_listing()
                    processes = [(int(fields[0]), fields[1])
                                 for line in listing.stdout.splitlines()
                                 if len(fields := line.split()) >= 2]
                except (OSError, subprocess.SubprocessError, ValueError) as error:
                    # Preflight is not a promise that a later ps process can
                    # start/finish. Keep the session identity pinned and use
                    # the already qualified kernel inspector, without retrying ps.
                    inspection_error = error
            if processes is None:
                processes = _native_session_processes(leader)
            active = []
            for pid, state in processes:
                if pid == leader or pid == exclude_pid or state.startswith("Z"):
                    continue
                try:
                    if os.getsid(pid) == leader:
                        active.append(pid)
                except (ProcessLookupError, PermissionError):
                    pass
            if not active:
                break
            for pid in active:
                try:
                    if os.getsid(pid) == leader:
                        os.kill(pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            if time.monotonic() >= deadline:
                raise TimeoutError("owned session descendants did not exit")
            time.sleep(0.02)
    finally:
        if not leader_exited:
            try:
                os.killpg(leader, signal.SIGKILL)
            except ProcessLookupError:
                pass
    if inspection_error is not None:
        # run's finally reaps the pinned launcher before this error escapes.
        raise inspection_error


def _windows_physical_complete(active, signals):
    # Empty membership may precede a retained process identity's exit signal.
    return active == 0 and all(signal == 0 for signal in signals)


def _retain_windows_identities(kernel, handle, identities):
    import ctypes
    from ctypes import wintypes
    kernel.QueryInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p,
                                                 wintypes.DWORD, ctypes.c_void_p]
    capacity = 32
    while True:
        buffer = ctypes.create_string_buffer(8 + capacity * ctypes.sizeof(ctypes.c_size_t))
        if kernel.QueryInformationJobObject(handle, 3, buffer, len(buffer), None):
            break
        error = ctypes.get_last_error()
        if error != 234 or capacity >= 65536:
            raise ctypes.WinError(error)
        capacity *= 2
    count = ctypes.c_uint32.from_buffer(buffer, 4).value
    pids = (ctypes.c_size_t * count).from_buffer(buffer, 8)
    for pid in pids:
        if pid in identities:
            continue
        process = kernel.OpenProcess(0x100000 | 0x1000, False, pid)
        if not process:
            error = ctypes.get_last_error()
            if error == 87:  # An identity which has already exited needs no live wait.
                continue
            raise ctypes.WinError(error)
        member = wintypes.BOOL()
        if not kernel.IsProcessInJob(process, handle, ctypes.byref(member)):
            error = ctypes.get_last_error()
            kernel.CloseHandle(process)
            raise ctypes.WinError(error)
        if member.value:
            identities[pid] = process
        else:
            kernel.CloseHandle(process)


def _terminate_windows_job(kernel, handle, identities):
    import ctypes
    from ctypes import wintypes

    class Accounting(ctypes.Structure):
        _fields_ = [(name, ctypes.c_longlong) for name in (
            "TotalUserTime", "TotalKernelTime", "ThisPeriodTotalUserTime", "ThisPeriodTotalKernelTime"
        )] + [(name, wintypes.DWORD) for name in (
            "TotalPageFaultCount", "TotalProcesses", "ActiveProcesses", "TotalTerminatedProcesses"
        )]

    kernel.TerminateJobObject.argtypes = [wintypes.HANDLE, wintypes.UINT]
    kernel.QueryInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p,
                                                 wintypes.DWORD, ctypes.c_void_p]
    _retain_windows_identities(kernel, handle, identities)
    if not kernel.TerminateJobObject(handle, 1):
        raise ctypes.WinError(ctypes.get_last_error())
    deadline = time.monotonic() + 10
    while True:
        accounting = Accounting()
        if not kernel.QueryInformationJobObject(handle, 1, ctypes.byref(accounting),
                                                ctypes.sizeof(accounting), None):
            raise ctypes.WinError(ctypes.get_last_error())
        _retain_windows_identities(kernel, handle, identities)
        signals = [kernel.WaitForSingleObject(process, 0) for process in identities.values()]
        if any(signal == 0xFFFFFFFF for signal in signals):
            raise ctypes.WinError(ctypes.get_last_error())
        if _windows_physical_complete(accounting.ActiveProcesses, signals):
            return
        if time.monotonic() >= deadline:
            raise TimeoutError("owned Windows job processes did not exit")
        time.sleep(0.02)


def _forward_captured_output(source, stream, limit):
    source.seek(0)
    data = source.read(limit + 1)
    clipped = data[:limit]
    if len(data) > limit:
        clipped += b"\n[owned captured output truncated]\n"
    binary = getattr(stream, "buffer", None)
    if binary is not None:
        binary.write(clipped)
        binary.flush()
    else:
        stream.write(clipped.decode(errors="replace"))
        stream.flush()


def run(args, *, timeout, cwd=None, env=None, stdin=None, text=False, capture_output=False, check=False):
    previous = {}
    if os.name != "nt" and threading.current_thread() is threading.main_thread():
        def interrupted(signum, _frame):
            raise SystemExit(128 + signum)
        for signum in (signal.SIGTERM, signal.SIGHUP):
            previous[signum] = signal.signal(signum, interrupted)
    try:
        return _run(args, timeout=timeout, cwd=cwd, env=env, stdin=stdin,
                    text=text, capture_output=capture_output, check=check)
    finally:
        for signum, handler in previous.items():
            signal.signal(signum, handler)


def _run(args, *, timeout, cwd=None, env=None, stdin=None, text=False, capture_output=False, check=False):
    """Run in an owned tree; None leaves timing to the outer job guard."""
    if timeout is None and stdin != subprocess.DEVNULL:
        raise ValueError("no-deadline commands require DEVNULL stdin")
    nested = _is_nested()
    if os.name != "nt" and not nested:
        _check_session_inspection(native_only=True)
    with tempfile.TemporaryDirectory(prefix="sc-test-owned-") as temp:
        root = Path(temp)
        config = root / "command.json"
        start = root / "start"
        status = root / "status"
        gate_read = gate_write = None
        if os.name != "nt":
            gate_read, gate_write = os.pipe()
        stdin_gate = os.name == "nt" and stdin == subprocess.DEVNULL
        config.write_text(json.dumps({"args": list(map(str, args)), "start": str(start), "status": str(status),
                                      "stdin_gate": stdin_gate, "gate_fd": gate_read}))
        child_env = dict(os.environ if env is None else env)
        child_env.pop(_MARKER, None)
        with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
            try:
                child = subprocess.Popen(
                    [sys.executable, str(Path(__file__).resolve()), "--launch", str(config)], cwd=cwd,
                    env=child_env, stdin=subprocess.PIPE if stdin_gate else stdin,
                    stdout=out if capture_output else None,
                    stderr=err if capture_output else None, start_new_session=(os.name != "nt" and not nested),
                    **({"pass_fds": (gate_read,)} if gate_read is not None else {}),
                )
            except BaseException:
                if gate_read is not None:
                    os.close(gate_read)
                    os.close(gate_write)
                raise
            if gate_read is not None:
                os.close(gate_read)
            job = None
            timed_out = False
            launcher_exit = None
            result = None
            try:
                if os.name == "nt":
                    job = _windows_job(child)
                if gate_write is not None:
                    os.write(gate_write, b"1")
                elif stdin_gate:
                    child.stdin.write(b"1")
                    child.stdin.flush()
                else:
                    start.touch()
                deadline = None if timeout is None else time.monotonic() + timeout
                while not status.exists():
                    if job is not None:
                        _retain_windows_identities(*job)
                    if os.name == "nt":
                        launcher_exit = child.poll()
                    else:
                        launcher_exit = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
                    if launcher_exit is not None:
                        # The launcher publishes the status atomically before
                        # exiting; check again after observing its exit.
                        if not status.exists():
                            break
                        launcher_exit = None
                        break
                    if deadline is not None and time.monotonic() >= deadline:
                        timed_out = True
                        break
                    time.sleep(0.02)
                if not timed_out and launcher_exit is None:
                    result = json.loads(status.read_text())["returncode"]
            finally:
                # The launcher stays alive until cleanup, pinning the process-group ID.
                try:
                    if job is not None:
                        kernel, handle, identities = job
                        try:
                            _terminate_windows_job(kernel, handle, identities)
                        finally:
                            for process in identities.values():
                                kernel.CloseHandle(process)
                            kernel.CloseHandle(handle)
                    elif not nested and os.name != "nt":
                        _stop_owned_session(child.pid, native_only=True,
                                            leader_exited=launcher_exit is not None)
                    else:
                        try:
                            child.kill()
                        except ProcessLookupError:
                            pass
                finally:
                    child.wait(timeout=10)
                    if gate_write is not None:
                        os.close(gate_write)
                    elif stdin_gate:
                        child.stdin.close()
                if nested and os.name != "nt" and (timed_out or result != 0):
                    # Abort the enclosing owned tree as well: descendants may
                    # still hold the driver's captured output pipes open.
                    try:
                        if capture_output:
                            # The caller dies with this group. Retain the
                            # command's diagnostics before aborting it.
                            _forward_captured_output(out, sys.stdout, 32 * 1024 * 1024)
                            _forward_captured_output(err, sys.stderr, 65536)
                            reason = ("timed out" if timed_out else
                                      f"failed with exit status {result}")
                            print(f"owned nested command {reason}", file=sys.stderr, flush=True)
                    finally:
                        os.killpg(int(os.environ[_MARKER]), signal.SIGTERM)
            out.seek(0)
            err.seek(0)
            stdout = out.read(32 * 1024 * 1024 + 1) if capture_output else None
            stderr = err.read(65536) if capture_output else None
            if stdout is not None and len(stdout) > 32 * 1024 * 1024:
                raise RuntimeError("owned command stdout exceeded 32 MiB")
            if text:
                stdout = stdout.decode(errors="replace") if stdout is not None else None
                stderr = stderr.decode(errors="replace") if stderr is not None else None
            if timed_out:
                raise subprocess.TimeoutExpired(args, timeout, output=stdout, stderr=stderr)
            if launcher_exit is not None:
                raise RuntimeError(f"owned launcher exited before publishing status: {launcher_exit}; stdout: {stdout!r}; stderr: {stderr!r}")
            completed = subprocess.CompletedProcess(args, result, stdout, stderr)
            if check:
                completed.check_returncode()
            return completed


def _launch(config_path):
    config = json.loads(Path(config_path).read_text())
    start, status = Path(config["start"]), Path(config["status"])
    gate_fd = config.get("gate_fd")
    if gate_fd is not None:
        with os.fdopen(gate_fd, "rb", buffering=0) as gate:
            if gate.read(1) != b"1":
                return 1
            subprocess.Popen([sys.executable, str(Path(__file__).resolve()), "--watch", str(os.getsid(0))],
                             stdin=gate, process_group=0)
    elif config.get("stdin_gate", False):
        if sys.stdin.buffer.read(1) != b"1":
            return 1
    else:
        deadline = time.monotonic() + 30
        while not start.exists():
            if time.monotonic() >= deadline:
                return 1
            time.sleep(0.02)
    os.environ[_MARKER] = "job" if os.name == "nt" else str(os.getsid(0))
    if os.name != "nt":
        def abort(_signum, _frame):
            temporary = status.with_suffix(".tmp")
            temporary.write_text(json.dumps({"returncode": 124}))
            os.replace(temporary, status)
            while True:
                time.sleep(1)
        signal.signal(signal.SIGTERM, abort)
    try:
        result_code = subprocess.run(config["args"], check=False,
                                     stdin=subprocess.DEVNULL if config.get("stdin_gate", False) else None).returncode
    except OSError as error:
        print(f"owned command failed to start: {error}", file=sys.stderr)
        result_code = 127
    temporary = status.with_suffix(".tmp")
    temporary.write_text(json.dumps({"returncode": result_code}))
    os.replace(temporary, status)
    if config.get("notify_status", False):
        print(f"SC_WITNESS_STATUS {result_code}", flush=True)
    while True:
        time.sleep(1)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--launch":
        sys.exit(_launch(sys.argv[2]))
    if len(sys.argv) == 3 and sys.argv[1] == "--watch" and os.name != "nt":
        if sys.stdin.buffer.read(1) == b"":
            _stop_owned_session(int(sys.argv[2]), native_only=True, exclude_pid=os.getpid())
        sys.exit(0)
    sys.exit(2)
