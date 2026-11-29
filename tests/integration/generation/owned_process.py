"""Bounded ownership for test command trees, including nested recipe wrappers."""

import errno
import json
import os
import queue
import select
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path


_MARKER = "SC_RUNTIME_TEST_OWNED_SESSION"
_HANG_BACKSTOP = 300


class InjectedExpiry(subprocess.TimeoutExpired):
    def __str__(self):
        return f"controlled expiry for {self.cmd!r}"


def _read_launch_events(fd, events):
    try:
        with os.fdopen(fd, "rb", buffering=0) as source:
            for line in source:
                try:
                    events.put(("status", json.loads(line)["returncode"]))
                except (ValueError, KeyError, TypeError) as error:
                    events.put(("error", f"invalid launcher event: {error}"))
                    return
    except OSError as error:
        events.put(("error", f"launcher control read failed: {error}"))
        return
    events.put(("eof", None))


def _wait_process(process, label):
    events = queue.Queue()
    def wait():
        try:
            events.put(("exit", process.wait()))
        except BaseException as error:
            events.put(("error", error))
    threading.Thread(target=wait, daemon=True).start()
    try:
        kind, value = events.get(timeout=_HANG_BACKSTOP)
    except queue.Empty as error:
        try:
            process.kill()
        except ProcessLookupError:
            pass
        try:
            events.get(timeout=_HANG_BACKSTOP)
        except queue.Empty as unreaped:
            raise TimeoutError(f"HANG reclaiming {label} pid {process.pid}") from unreaped
        raise TimeoutError(f"HANG waiting for {label} pid {process.pid}; killed and reaped") from error
    if kind == "error":
        raise value
    return value


def _windows_pipe_options(gate_fd, event_fd):
    import msvcrt
    handles = [msvcrt.get_osfhandle(gate_fd), msvcrt.get_osfhandle(event_fd)]
    for handle in handles:
        os.set_handle_inheritable(handle, True)
    startup = subprocess.STARTUPINFO()
    startup.lpAttributeList = {"handle_list": handles}
    return handles, startup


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

    class CompletionPort(ctypes.Structure):
        _fields_ = [("CompletionKey", ctypes.c_void_p), ("CompletionPort", wintypes.HANDLE)]

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateJobObjectW.restype = wintypes.HANDLE
    kernel.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
    kernel.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    kernel.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.CreateIoCompletionPort.argtypes = [wintypes.HANDLE, wintypes.HANDLE, ctypes.c_size_t, wintypes.DWORD]
    kernel.CreateIoCompletionPort.restype = wintypes.HANDLE
    job = kernel.CreateJobObjectW(None, None)
    if not job:
        raise ctypes.WinError(ctypes.get_last_error())
    limits = Extended()
    limits.BasicLimitInformation.LimitFlags = 0x2000  # KILL_ON_JOB_CLOSE
    port = kernel.CreateIoCompletionPort(wintypes.HANDLE(-1), None, 0, 1)
    if not port:
        error = ctypes.get_last_error()
        kernel.CloseHandle(job)
        raise ctypes.WinError(error)
    association = CompletionPort(None, port)
    if (not kernel.SetInformationJobObject(job, 9, ctypes.byref(limits), ctypes.sizeof(limits))
            or not kernel.SetInformationJobObject(job, 7, ctypes.byref(association), ctypes.sizeof(association))
            or not kernel.AssignProcessToJobObject(job, wintypes.HANDLE(int(process._handle)))):
        error = ctypes.get_last_error()
        kernel.CloseHandle(port)
        kernel.CloseHandle(job)
        raise ctypes.WinError(error)
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.IsProcessInJob.argtypes = [wintypes.HANDLE, wintypes.HANDLE, ctypes.POINTER(wintypes.BOOL)]
    kernel.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
    return kernel, job, {}, port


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
    del native_only  # Kept for the Rust bridge; native inspection is required.
    try:
        own_pid = os.getpid()
        session = os.getsid(own_pid)
        if not any(pid == own_pid for pid, _state in _native_session_processes(session)):
            raise RuntimeError("native inspector did not list the current process")
    except (OSError, subprocess.SubprocessError, RuntimeError) as error:
        raise RuntimeError("owned command refused: Unix session inspection unavailable") from error


def _stop_owned_session(leader, *, native_only=False, leader_exited=False, exclude_pid=None,
                        _now=time.monotonic):
    """Stop the pinned session and wait for each physical exit event."""
    del native_only  # Native inspection is the sole success path.
    deadline = _now() + 300  # Failure-only HANG backstop.
    live = []
    confirmed_gone = set()
    try:
        if not leader_exited:
            try:
                os.killpg(leader, signal.SIGSTOP)
            except ProcessLookupError:
                pass
        while True:
            live = [pid for pid, state in _native_session_processes(leader)
                    if pid not in (leader, exclude_pid) and not state.startswith("Z")]
            if not live:
                return
            if _now() >= deadline:
                raise TimeoutError(f"HANG enumerating owned session; survivors: {live}")
            vanished = set()
            observed_exit = False
            for pid in live:
                if _now() >= deadline:
                    raise TimeoutError(f"HANG observing owned session; survivors: {live}")
                try:
                    if os.getsid(pid) != leader:
                        vanished.add(pid)
                        continue
                except ProcessLookupError:
                    vanished.add(pid)
                    continue
                if sys.platform == "darwin":
                    queue = select.kqueue()
                    try:
                        try:
                            event = select.kevent(pid, filter=select.KQ_FILTER_PROC,
                                                 flags=select.KQ_EV_ADD | select.KQ_EV_ONESHOT,
                                                 fflags=select.KQ_NOTE_EXIT)
                            queue.control([event], 0, 0)
                        except ProcessLookupError:
                            vanished.add(pid)
                            continue
                        try:
                            os.kill(pid, signal.SIGKILL)
                        except ProcessLookupError:
                            pass  # Registration preceded exit, so its event is retained.
                        if not queue.control(None, 1, max(0, deadline - _now())):
                            raise TimeoutError(f"HANG waiting for owned descendant {pid}; survivors: {live}")
                        observed_exit = True
                    finally:
                        queue.close()
                elif (sys.platform.startswith("linux") and hasattr(os, "pidfd_open")
                      and hasattr(signal, "pidfd_send_signal")):
                    try:
                        fd = os.pidfd_open(pid)
                    except ProcessLookupError:
                        vanished.add(pid)
                        continue
                    try:
                        try:
                            signal.pidfd_send_signal(fd, signal.SIGKILL)
                        except ProcessLookupError:
                            pass  # The retained pidfd still becomes readable.
                        if not select.select([fd], [], [], max(0, deadline - _now()))[0]:
                            raise TimeoutError(f"HANG waiting for owned descendant {pid}; survivors: {live}")
                        observed_exit = True
                    finally:
                        os.close(fd)
                else:
                    raise RuntimeError("owned session exit notifications unavailable on this platform")
            if not observed_exit and set(live) <= confirmed_gone and set(live) <= vanished:
                # Each stale PID was checked again and no longer denotes a
                # member of this session. No exit event can now be registered.
                return
            confirmed_gone.update(vanished)
    finally:
        try:
            for pid, state in _native_session_processes(leader):
                if pid not in (leader, exclude_pid) and not state.startswith("Z"):
                    try:
                        if os.getsid(pid) == leader:
                            os.kill(pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
        finally:
            if not leader_exited:
                try:
                    os.killpg(leader, signal.SIGKILL)
                except ProcessLookupError:
                    pass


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


def _terminate_windows_job(kernel, handle, identities, port, *, _now=time.monotonic):
    import ctypes
    from ctypes import wintypes
    kernel.TerminateJobObject.argtypes = [wintypes.HANDLE, wintypes.UINT]
    kernel.GetQueuedCompletionStatus.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD),
                                                  ctypes.POINTER(ctypes.c_size_t),
                                                  ctypes.POINTER(ctypes.c_void_p), wintypes.DWORD]
    _retain_windows_identities(kernel, handle, identities)
    if not kernel.TerminateJobObject(handle, 1):
        raise ctypes.WinError(ctypes.get_last_error())
    deadline = _now() + _HANG_BACKSTOP
    while True:
        message = wintypes.DWORD()
        key = ctypes.c_size_t()
        value = ctypes.c_void_p()
        remaining = max(0, int((deadline - _now()) * 1000))
        ok = kernel.GetQueuedCompletionStatus(port, ctypes.byref(message), ctypes.byref(key),
                                               ctypes.byref(value), remaining)
        if not ok:
            error = ctypes.get_last_error()
            if error == 258:
                raise TimeoutError(f"HANG waiting for Windows job exit; retained PIDs: {list(identities)}")
            raise ctypes.WinError(error)
        if message.value == 4:  # JOB_OBJECT_MSG_ACTIVE_PROCESS_ZERO
            break
    for pid, process in identities.items():
        remaining = max(0, int((deadline - _now()) * 1000))
        result = kernel.WaitForSingleObject(process, remaining)
        if result == 258:
            raise TimeoutError(f"HANG waiting for Windows process {pid}; retained PIDs: {list(identities)}")
        if result != 0:
            raise ctypes.WinError(ctypes.get_last_error())


def _capture_snapshot(source, limit):
    if os.name == "nt":
        import ctypes
        import msvcrt
        from ctypes import wintypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.ReOpenFile.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD]
        kernel.ReOpenFile.restype = wintypes.HANDLE
        handle = kernel.ReOpenFile(msvcrt.get_osfhandle(source.fileno()), 0x80000000, 7, 0)
        if handle == wintypes.HANDLE(-1).value:
            raise ctypes.WinError(ctypes.get_last_error())
        try:
            fd = msvcrt.open_osfhandle(handle, os.O_RDONLY | os.O_BINARY)
        except BaseException:
            kernel.CloseHandle(handle)
            raise
        with os.fdopen(fd, "rb") as reopened:
            return reopened.read(limit + 1)
    if not hasattr(os, "pread"):
        raise RuntimeError("owned output forwarding requires positional file reads")
    chunks = []
    offset = 0
    while offset <= limit:
        chunk = os.pread(source.fileno(), min(65536, limit + 1 - offset), offset)
        if not chunk:
            break
        chunks.append(chunk)
        offset += len(chunk)
    return b"".join(chunks)


def _forward_captured_output(source, stream, limit):
    data = _capture_snapshot(source, limit)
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


def run(args, *, timeout, cwd=None, env=None, stdin=None, text=False, capture_output=False, check=False, _expiry=None):
    previous = {}
    if os.name != "nt" and threading.current_thread() is threading.main_thread():
        def interrupted(signum, _frame):
            raise SystemExit(128 + signum)
        for signum in (signal.SIGTERM, signal.SIGHUP):
            previous[signum] = signal.signal(signum, interrupted)
    try:
        return _run(args, timeout=timeout, cwd=cwd, env=env, stdin=stdin,
                    text=text, capture_output=capture_output, check=check, expiry=_expiry)
    finally:
        for signum, handler in previous.items():
            signal.signal(signum, handler)


def _run(args, *, timeout, cwd=None, env=None, stdin=None, text=False, capture_output=False, check=False, expiry=None):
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
        gate_read, gate_write = os.pipe()
        event_read, event_write = os.pipe()
        life_read = life_write = None
        if os.name != "nt":
            life_read, life_write = os.pipe()
        handles = None
        if os.name == "nt":
            handles, startup = _windows_pipe_options(gate_read, event_write)
            pipe_options = {"startupinfo": startup, "close_fds": True}
            pipe_config = {"gate_handle": handles[0], "event_handle": handles[1]}
        else:
            pipe_options = {"pass_fds": (gate_read, event_write)}
            pipe_config = {"gate_fd": gate_read, "event_fd": event_write}
        config.write_text(json.dumps({"args": list(map(str, args)), "start": str(start), "status": str(status),
                                      **pipe_config}))
        child_env = dict(os.environ if env is None else env)
        child_env.pop(_MARKER, None)
        with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
            try:
                child = subprocess.Popen(
                    [sys.executable, str(Path(__file__).resolve()), "--launch", str(config)], cwd=cwd,
                    env=child_env, stdin=stdin,
                    stdout=out if capture_output else None,
                    stderr=err if capture_output else None, start_new_session=(os.name != "nt" and not nested),
                    **pipe_options,
                )
            except BaseException:
                os.close(gate_read)
                os.close(gate_write)
                os.close(event_read)
                os.close(event_write)
                if life_read is not None:
                    os.close(life_read)
                    os.close(life_write)
                raise
            finally:
                if handles is not None:
                    for handle in handles:
                        try:
                            os.set_handle_inheritable(handle, False)
                        except OSError:
                            pass  # The failed spawn may already have closed the handle.
            os.close(gate_read)
            os.close(event_write)
            events = queue.Queue()
            threading.Thread(target=_read_launch_events, args=(event_read, events), daemon=True).start()
            if life_read is not None:
                try:
                    session = os.getsid(child.pid)
                except BaseException:
                    try:
                        try:
                            child.kill()
                        except ProcessLookupError:
                            pass
                        _wait_process(child, "launcher after session inspection failure")
                    finally:
                        os.close(gate_write)
                        os.close(life_read)
                        os.close(life_write)
                    raise
                try:
                    watcher = subprocess.Popen(
                        [sys.executable, str(Path(__file__).resolve()), "--watch", str(session)],
                        stdin=life_read, stdout=out if capture_output else None,
                        stderr=err if capture_output else None, start_new_session=True,
                    )
                except BaseException:
                    try:
                        if nested:
                            # The unreleased launcher has no target yet; the
                            # session is shared with our caller and must not be
                            # killed just because its watcher failed to start.
                            try:
                                child.kill()
                            except ProcessLookupError:
                                pass
                        else:
                            _stop_owned_session(session, native_only=True)
                    finally:
                        _wait_process(child, "launcher")
                        os.close(gate_write)
                        os.close(life_read)
                        os.close(life_write)
                    raise
                os.close(life_read)
            if expiry is not None:
                def inject_expiry():
                    expiry.wait()
                    events.put(("expiry", "injected"))
                threading.Thread(target=inject_expiry, daemon=True).start()
            job = None
            timed_out = False
            injected_expiry = False
            launcher_exit = None
            result = None
            try:
                if os.name == "nt":
                    job = _windows_job(child)
                os.write(gate_write, b"1")
                try:
                    kind, value = events.get(timeout=_HANG_BACKSTOP if timeout is None else timeout)
                except queue.Empty:
                    kind, value = "expiry", None
                if kind == "status":
                    result = value
                elif kind == "expiry":
                    timed_out = True
                    injected_expiry = value == "injected"
                else:
                    launcher_exit = f"{kind}: {value}"
            finally:
                # Keep the leader pinned until the session/job has been reclaimed.
                pending = sys.exc_info()[1]
                cleanup_errors = []
                try:
                    if job is not None:
                        kernel, handle, identities, port = job
                        try:
                            _terminate_windows_job(kernel, handle, identities, port)
                        finally:
                            for process in identities.values():
                                kernel.CloseHandle(process)
                            kernel.CloseHandle(port)
                            kernel.CloseHandle(handle)
                    elif not nested and os.name != "nt":
                        _stop_owned_session(child.pid, native_only=True,
                                            leader_exited=launcher_exit is not None)
                    else:
                        try:
                            child.kill()
                        except ProcessLookupError:
                            pass
                except Exception as error:
                    cleanup_errors.append(f"tree cleanup: {error}")
                try:
                    _wait_process(child, "launcher")
                except Exception as error:
                    cleanup_errors.append(f"launcher cleanup: {error}")
                os.close(gate_write)
                if life_write is not None:
                    try:
                        if not cleanup_errors:
                            os.write(life_write, b"D")
                    except OSError as error:
                        cleanup_errors.append(f"watchdog release: {error}")
                    finally:
                        os.close(life_write)
                    try:
                        _wait_process(watcher, "watchdog")
                    except Exception as error:
                        cleanup_errors.append(f"watchdog cleanup: {error}")
                if cleanup_errors:
                    stdout_snapshot = _capture_snapshot(out, 32 * 1024 * 1024) if capture_output else None
                    stderr_snapshot = _capture_snapshot(err, 65536) if capture_output else None
                    detail = (f"owned cleanup failed: {cleanup_errors}; command result: {result}; "
                              f"stdout: {stdout_snapshot!r}; stderr: {stderr_snapshot!r}")
                    if pending is not None:
                        pending.add_note(detail)
                    elif not (nested and os.name != "nt"):
                        raise RuntimeError(detail)
                if nested and os.name != "nt" and (timed_out or result != 0 or cleanup_errors):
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
                        if cleanup_errors:
                            print(detail, file=sys.stderr, flush=True)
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
                error_type = InjectedExpiry if injected_expiry else subprocess.TimeoutExpired
                raise error_type(args, _HANG_BACKSTOP if timeout is None else timeout,
                                 output=stdout, stderr=stderr)
            if launcher_exit is not None:
                raise RuntimeError(f"owned launcher exited before publishing status: {launcher_exit}; stdout: {stdout!r}; stderr: {stderr!r}")
            completed = subprocess.CompletedProcess(args, result, stdout, stderr)
            if check:
                completed.check_returncode()
            return completed


def _launch(config_path):
    config = json.loads(Path(config_path).read_text())
    start, status = Path(config["start"]), Path(config["status"])
    if "gate_handle" in config:
        import msvcrt
        config["gate_fd"] = msvcrt.open_osfhandle(config["gate_handle"], os.O_RDONLY | os.O_BINARY)
        config["event_fd"] = msvcrt.open_osfhandle(config["event_handle"], os.O_WRONLY | os.O_BINARY)
        os.set_inheritable(config["event_fd"], False)
    gate_fd = config.get("gate_fd")
    if gate_fd is not None:
        with os.fdopen(gate_fd, "rb", buffering=0) as gate:
            if gate.read(1) != b"1":
                return 1
    elif config.get("stdin_gate", False):
        if sys.stdin.buffer.read(1) != b"1":
            return 1
    else:
        if not start.exists():
            print("owned launcher start gate was not released", file=sys.stderr, flush=True)
            return 1
    os.environ[_MARKER] = "job" if os.name == "nt" else str(os.getsid(0))
    def publish_status(code):
        temporary = status.with_suffix(".tmp")
        temporary.write_text(json.dumps({"returncode": code}))
        os.replace(temporary, status)
        if config.get("event_fd") is not None:
            os.write(config["event_fd"], (json.dumps({"returncode": code}) + "\n").encode())
    if os.name != "nt":
        def abort(_signum, _frame):
            publish_status(124)
            threading.Event().wait()
        signal.signal(signal.SIGTERM, abort)
    try:
        result_code = subprocess.run(config["args"], check=False,
                                     stdin=subprocess.DEVNULL if config.get("stdin_gate", False) else None).returncode
    except OSError as error:
        print(f"owned command failed to start: {error}", file=sys.stderr)
        result_code = 127
    publish_status(result_code)
    if config.get("notify_status", False):
        print(f"SC_WITNESS_STATUS {result_code}", flush=True)
    threading.Event().wait()


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--launch":
        sys.exit(_launch(sys.argv[2]))
    if len(sys.argv) == 3 and sys.argv[1] == "--watch" and os.name != "nt":
        if sys.stdin.buffer.read(1) == b"":
            _stop_owned_session(int(sys.argv[2]), native_only=True)
        sys.exit(0)
    sys.exit(2)
