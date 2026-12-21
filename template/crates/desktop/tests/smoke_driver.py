"""Drive the desktop smoke test through tauri-driver (run by native-smoke.sh)."""

import os
import re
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


# Failure-only bounds, each well inside the step's `timeout 1800s`; a correct
# run ends on events long before any of them and never depends on their values.
READY_BOUND = 120
NODE_BOUND = 900


def stop(driver, reader):
    # strace leads its own session (start_new_session); tauri-driver,
    # WebKitWebDriver and the desktop app stay in that process group even after
    # strace detaches, so killing the group ends them all. A survivor would keep
    # the pipe open and hang reader.join().
    try:
        os.killpg(driver.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    driver.wait()
    reader.join()


def main():
    while True:
        port, native_port = select_ports()
        driver = subprocess.Popen(
            [
                "strace",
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
        # Readiness is known; detach strace (SIGINT makes it release every
        # tracee) so the desktop app and its daemon start untraced. A traced
        # start took about 26 s in CI.
        driver.send_signal(signal.SIGINT)
        driver.wait()
        try:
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
