"""Drive the desktop smoke test through tauri-driver (run by native-smoke.sh)."""

import os
import re
import select
import signal
import socket
import subprocess
import sys
import threading


def select_ports():
    sockets = [socket.socket(), socket.socket()]
    try:
        for sock in sockets:
            sock.bind(("127.0.0.1", 0))
        return [sock.getsockname()[1] for sock in sockets]
    finally:
        for sock in sockets:
            sock.close()


# Failure-only bounds, each well inside the step's `timeout 420s`; a correct
# run ends on events long before any of them and never depends on their values.
READY_BOUND = 60
NODE_BOUND = 300
DETACH_BOUND = 10


def stop(driver, reader):
    # tauri-driver leads its own session (strace -D preserves its parent).
    # WebKitWebDriver, the tracer and the app share that process group,
    # so killing the group ends them all. A survivor would keep
    # the pipe open and hang reader.join().
    try:
        os.killpg(driver.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    driver.wait()
    reader.join()


def detach(driver):
    # With -D the Popen child is tauri-driver; its tracer is a grandchild.
    # Interrupting a launcher strace kills the drivers it started.
    with open(f"/proc/{driver.pid}/status", encoding="utf-8") as status:
        tracer = next(
            (int(line.split()[1]) for line in status if line.startswith("TracerPid:")),
            0,
        )
    if not tracer:
        sys.exit("DESKTOP.SMOKE_TRACER_MISSING: driver has no tracer at readiness")
    # Wait for the tracer's exit event before starting the app, so its sandbox
    # never inherits a tracer. No polling or guessed delay is involved.
    tracer_fd = os.pidfd_open(tracer)
    try:
        os.kill(tracer, signal.SIGINT)
        if not select.select([tracer_fd], [], [], DETACH_BOUND)[0]:
            sys.exit("DESKTOP.SMOKE_DETACH_HUNG: tracer did not exit")
    finally:
        os.close(tracer_fd)


def main():
    while True:
        port, native_port = select_ports()
        driver = subprocess.Popen(
            [
                "strace",
                "-D",
                "-I",
                "1",  # A daemonized tracer otherwise ignores SIGINT.
                "-f",
                "-yy",
                "-e",
                "trace=execve,bind,listen",
                "tauri-driver",
                "--port",
                str(port),
                "--native-port",
                str(native_port),
                "--native-driver",
                "/usr/bin/WebKitWebDriver",
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            bufsize=1,
            start_new_session=True,
        )
        ready = threading.Event()
        ports = set()
        errors = []

        def observe():
            native_pid = None
            for line in driver.stdout:
                sys.stderr.write(line)
                match = re.search(
                    r'^\[pid\s+(\d+)\].*execve\("/usr/bin/WebKitWebDriver"', line
                )
                if match:
                    native_pid = match.group(1)
                match = re.search(r"listen\(.*TCP:\[[^]]*:(\d+)\].*\)\s*=\s*0\b", line)
                if match and int(match.group(1)) in (port, native_port):
                    ports.add(int(match.group(1)))
                    if ports == {port, native_port}:
                        ready.set()
                if (
                    (
                        "EADDRINUSE" in line
                        and ("bind(" in line or "bind resumed" in line)
                    )
                    or "can not listen to address" in line
                    or (
                        native_pid
                        and re.search(
                            r"^\[pid\s+" + native_pid + r"\].*\+\+\+ (exited|killed)",
                            line,
                        )
                    )
                ):
                    errors.append(line.strip())
                    ready.set()
            ready.set()

        reader = threading.Thread(target=observe, daemon=True)
        reader.start()
        if not ready.wait(READY_BOUND):
            stop(driver, reader)
            sys.exit(
                f"DESKTOP.SMOKE_DRIVER_NOT_READY: no listen on {port}/{native_port} within {READY_BOUND} s"
            )
        if errors or ports != {port, native_port}:
            stop(driver, reader)
            print(
                f"WebDriver bind failed; retrying with fresh ports: {errors}, bound={sorted(ports)}",
                file=sys.stderr,
            )
            continue
        try:
            detach(driver)
            env = dict(os.environ, SC_WEBDRIVER_PORT=str(port))
            try:
                subprocess.run(
                    ["node", "--test", "ui/test/desktop.spec.ts"],
                    env=env,
                    check=True,
                    timeout=NODE_BOUND,
                )
            except subprocess.TimeoutExpired:
                sys.exit(
                    f"DESKTOP.SMOKE_HUNG: desktop.spec.ts did not finish within {NODE_BOUND} s"
                )
        finally:
            stop(driver, reader)
        break


if __name__ == "__main__":
    main()
