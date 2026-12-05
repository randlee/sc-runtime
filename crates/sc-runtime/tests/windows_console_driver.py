"""Native isolated console-event proof with the shared bounded process-tree owner."""

from __future__ import annotations

from concurrent.futures import Future
import ctypes
from ctypes import wintypes
import http.client
import importlib.util
import json
import os
from pathlib import Path
import select
import socket
import subprocess
import sys
import tempfile
import threading

ROOT = Path(__file__).resolve().parents[3]


def owner_module():
    path = ROOT / "tests/integration/generation/owned_process.py"
    spec = importlib.util.spec_from_file_location("runtime_console_owner", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


WAIT = owner_module().HANG_GUARD  # Failure-only guard; notices decide success.


def console_environment():
    """Forward tool inputs and only guard values present in the real parent."""
    environment = owner_module().tool_environment()
    for key in (
        "SC_RUNTIME_EPHEMERAL_CI",
        "SC_RUNTIME_GHA_EPHEMERAL_SIGNAL_TEST",
        "GITHUB_ACTIONS",
        "RUNNER_ENVIRONMENT",
    ):
        if key in os.environ:
            environment[key] = os.environ[key]
    return environment


def guarded(stage, operation, *args, **kwargs):
    try:
        return operation(*args, **kwargs)
    except (TimeoutError, subprocess.TimeoutExpired) as error:
        if isinstance(error, subprocess.TimeoutExpired):
            for stream, data in (
                (sys.stdout, error.stdout),
                (sys.stderr, error.stderr),
            ):
                if data:
                    stream.write(
                        data.decode(errors="replace")
                        if isinstance(data, bytes)
                        else data
                    )
                    stream.flush()
        raise AssertionError(
            f"HANG waiting for {stage} after {getattr(error, 'timeout', WAIT)}s"
        ) from error


def observe_exit(child, notice, completion):
    try:
        completion.set_result(child.wait(timeout=WAIT))
    except BaseException as error:
        completion.set_exception(error)
    finally:
        notice.close()


def message(listener, expected, exited=None):
    if exited is not None:
        channel, completion = exited
        # One blocking wait: a control connection or the observer's exit EOF.
        ready, _, _ = guarded(
            f"console {expected} connection",
            select.select,
            [listener, channel],
            [],
            [],
            WAIT,
        )
        assert ready, f"HANG waiting for console {expected} connection after {WAIT}s"
        if channel in ready:
            channel.settimeout(WAIT)
            assert guarded(f"console {expected} exit EOF", channel.recv, 1) == b""
            status = guarded(
                f"console {expected} child-exit observation",
                completion.result,
                timeout=WAIT,
            )
            raise AssertionError(
                f"console child exited with {status} before {expected} connection (EOF)"
            )
    stream, _ = guarded(f"console {expected} connection", listener.accept)
    try:
        stream.settimeout(WAIT)
        with stream.makefile("rb") as notices:
            line = guarded(f"console {expected} message", notices.readline)
        assert line, f"console {expected} message missing: control EOF"
        notice = json.loads(line)
        assert notice["event"] == expected, notice
        return stream, notice
    except BaseException:
        stream.close()
        raise


def release(stream):
    stream.sendall(b"release\n")
    stream.close()


def console_sender(pid, event):
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    handler_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.DWORD)
    handler = handler_type(lambda _event: True)
    kernel.FreeConsole.argtypes = []
    kernel.FreeConsole.restype = wintypes.BOOL
    kernel.AttachConsole.argtypes = [wintypes.DWORD]
    kernel.AttachConsole.restype = wintypes.BOOL
    kernel.SetConsoleCtrlHandler.argtypes = [handler_type, wintypes.BOOL]
    kernel.SetConsoleCtrlHandler.restype = wintypes.BOOL
    kernel.GenerateConsoleCtrlEvent.argtypes = [wintypes.DWORD, wintypes.DWORD]
    kernel.GenerateConsoleCtrlEvent.restype = wintypes.BOOL
    kernel.FreeConsole()
    if not kernel.AttachConsole(pid):
        raise ctypes.WinError(ctypes.get_last_error())
    if not kernel.SetConsoleCtrlHandler(handler, True):
        raise ctypes.WinError(ctypes.get_last_error())
    if not kernel.GenerateConsoleCtrlEvent(event, 0):
        raise ctypes.WinError(ctypes.get_last_error())
    # Keep the callback alive while this controller is attached. The signal
    # targets only the new console owned by this test child, never the runner.
    return kernel, handler


def get(endpoint, path):
    host, port = endpoint.removeprefix("tcp:").rsplit(":", 1)
    connection = http.client.HTTPConnection(host, int(port), timeout=WAIT)
    try:
        connection.request("GET", path)
        response = connection.getresponse()
        return response.status, json.loads(response.read())
    finally:
        connection.close()


def scenario(binary, directory, event, early):
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(WAIT)
        environment = dict(
            console_environment(),
            SC_RUNTIME_CONSOLE_CHILD="1",
            SC_RUNTIME_CONSOLE_ROOT=str(directory),
            SC_RUNTIME_CONSOLE_CONTROL="%s:%s" % listener.getsockname(),
        )
        if early:
            environment["SC_RUNTIME_CONSOLE_EARLY"] = "1"
        exit_reader, exit_writer = socket.socketpair()
        with exit_reader, exit_writer, tempfile.TemporaryFile() as output:
            completion = Future()
            exited = (exit_reader, completion)
            attached = requester = observer = None
            child = subprocess.Popen(
                [binary, "--exact", "console_child", "--nocapture"],
                env=environment,
                stdin=subprocess.DEVNULL,
                stdout=output,
                stderr=subprocess.STDOUT,
                creationflags=subprocess.CREATE_NEW_CONSOLE,
            )
            try:
                observer = threading.Thread(
                    target=observe_exit, args=(child, exit_writer, completion)
                )
                observer.start()
                if early:
                    entered, _ = message(listener, "stores_entered", exited)
                    attached = console_sender(child.pid, event)
                    release(entered)
                receipt, notice = message(listener, "bound", exited)
                receipt.close()
                endpoint = notice["endpoint"]
                response = []
                if not early:
                    assert guarded("health response", get, endpoint, "/health") == (
                        200,
                        {
                            "version": "1",
                            "ok": True,
                            "data": {"status": "ok"},
                            "error": None,
                        },
                    )

                    def request():
                        try:
                            response.append(
                                guarded(
                                    "inflight HTTP response", get, endpoint, "/slow"
                                )
                            )
                        except Exception as error:
                            response.append(error)

                    requester = threading.Thread(target=request)
                    requester.start()
                    inflight, _ = message(listener, "inflight", exited)
                    attached = console_sender(child.pid, event)
                    release(inflight)
                cleanup, _ = message(listener, "cleanup", exited)
                # A real contender must see the old lock while cleanup owns it.
                probe_env = dict(environment, SC_RUNTIME_CONSOLE_LOCK_PROBE="1")
                probe = guarded(
                    "lock contender exit",
                    subprocess.run,
                    [binary, "--exact", "console_child", "--nocapture"],
                    env=probe_env,
                    stdin=subprocess.DEVNULL,
                    capture_output=True,
                    timeout=WAIT,
                    creationflags=subprocess.CREATE_NEW_CONSOLE,
                )
                assert probe.returncode == 0, probe.stdout + probe.stderr
                release(cleanup)
                assert guarded("console child exit", child.wait, timeout=WAIT) == 0
                if requester:
                    requester.join(timeout=WAIT)
                    assert not requester.is_alive(), (
                        "HANG waiting for inflight response thread"
                    )
                    assert response == [(200, "done")], response
                print(
                    json.dumps(
                        {
                            "signal": event,
                            "early": early,
                            "endpoint": endpoint,
                            "cleanup": 1,
                            "exit": 0,
                        }
                    ),
                    flush=True,
                )
            finally:
                if attached:
                    attached[0].FreeConsole()
                if child.poll() is None:
                    child.kill()
                    guarded("console child reap", child.wait, timeout=WAIT)
                if requester:
                    requester.join(timeout=WAIT)
                    assert not requester.is_alive(), (
                        "HANG reclaiming inflight response thread"
                    )
                if observer is not None and observer.ident is not None:
                    observer.join(timeout=WAIT)
                    assert not observer.is_alive(), (
                        "HANG reclaiming console child-exit observer"
                    )
                if child.returncode:
                    output.seek(0)
                    sys.stderr.buffer.write(output.read(65536))


def enable_ctrl_c_inheritance():
    # The outer process group disables Ctrl-C; children must inherit it enabled.
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.SetConsoleCtrlHandler.argtypes = [ctypes.c_void_p, wintypes.BOOL]
    kernel.SetConsoleCtrlHandler.restype = wintypes.BOOL
    if not kernel.SetConsoleCtrlHandler(None, False):
        raise ctypes.WinError(ctypes.get_last_error())


def worker(binary):
    enable_ctrl_c_inheritance()
    for event in (0, 1):  # real CTRL_C_EVENT and CTRL_BREAK_EVENT
        with tempfile.TemporaryDirectory(prefix="runtime-console-") as temporary:
            directory = Path(temporary)
            scenario(binary, directory, event, False)
            scenario(binary, directory, event, False)  # same-root clean restart
            scenario(binary, directory, event, True)  # signal during store setup


def compiler_diagnostics(output):
    """Extract human-readable rustc diagnostics from Cargo's JSON stream."""
    rendered = []
    for line in output.splitlines():
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        if isinstance(message, dict) and message.get("reason") == "compiler-message":
            diagnostic = message.get("message", {}).get("rendered")
            if diagnostic:
                rendered.append(diagnostic)
    return "".join(rendered)


def main():
    assert os.name == "nt", "native Windows only"
    assert all(
        os.environ.get(key) == value
        for key, value in {
            "SC_RUNTIME_EPHEMERAL_CI": "1",
            "SC_RUNTIME_GHA_EPHEMERAL_SIGNAL_TEST": "1",
            "GITHUB_ACTIONS": "true",
            "RUNNER_ENVIRONMENT": "github-hosted",
        }.items()
    ), "isolated GitHub-hosted CI only"
    if len(sys.argv) == 3 and sys.argv[1] == "--worker":
        worker(sys.argv[2])
        return
    owned = owner_module()
    build = guarded(
        "console fixture build",
        owned.run,
        [
            "cargo",
            "test",
            "-p",
            "sc-runtime",
            "--features",
            "test-util",
            "--test",
            "windows_console",
            "--no-run",
            "--message-format=json",
        ],
        cwd=ROOT,
        # Cargo is a build tool, not the console child under test. Preserve
        # MSVC/Windows SDK discovery variables for rustc's linker selection.
        timeout=WAIT,
        capture_output=True,
        text=True,
        env=dict(os.environ),
    )
    if build.returncode:
        raise RuntimeError(build.stderr + compiler_diagnostics(build.stdout))
    artifacts = [
        json.loads(line) for line in build.stdout.splitlines() if line.startswith("{")
    ]
    binaries = [
        entry["executable"]
        for entry in artifacts
        if entry.get("reason") == "compiler-artifact"
        and entry.get("target", {}).get("name") == "windows_console"
        and entry.get("executable")
    ]
    assert len(binaries) == 1, binaries
    result = guarded(
        "console worker completion",
        owned.run,
        [sys.executable, __file__, "--worker", binaries[0]],
        cwd=ROOT,
        timeout=2 * WAIT,
        capture_output=True,
        text=True,
        env=console_environment(),
    )
    print(result.stdout, end="")
    if result.returncode:
        raise RuntimeError(result.stderr)


if __name__ == "__main__":
    main()
