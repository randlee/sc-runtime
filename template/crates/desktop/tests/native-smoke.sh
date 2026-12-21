#!/usr/bin/env bash
set -euo pipefail

if [[ ${1:-} == install ]]; then
    sudo apt-get update
    driver_package=""
    for candidate in webkitgtk-webdriver webkit2gtk-driver; do
        if LC_ALL=C apt-cache policy "$candidate" | awk '$1 == "Candidate:" && $2 != "(none)" { found = 1 } END { exit !found }'; then
            driver_package=$candidate
            break
        fi
    done
    if [[ -z $driver_package ]]; then
        echo "DESKTOP.WEBKIT_DRIVER_MISSING: no installable WebKitGTK WebDriver package found" >&2
        exit 1
    fi
    sudo apt-get install -y libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev xvfb xauth "$driver_package" strace
    cargo install tauri-driver --version 2.2.0 --locked
    exit
fi

for tool in strace timeout xvfb-run tauri-driver WebKitWebDriver; do
    if ! command -v "$tool" >/dev/null; then
        echo "DESKTOP.SMOKE_TOOL_MISSING: $tool; run native-smoke.sh install" >&2
        exit 1
    fi
done
cargo build -p {{project-name}}-desktop
target_dir=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
export SC_DESKTOP_BINARY="$target_dir/debug/{{project-name}}-desktop"
# tauri-driver emits no readiness event; trace the drivers' actual listen calls.
# --seccomp-bpf stops tracees only on the traced calls, so tracing doesn't slow
# the desktop app's daemon start (an untuned strace -f made it take ~26 s).
exec timeout 1800s xvfb-run -a python3 - <<'PYDRIVER'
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
            sock.bind(('127.0.0.1', 0))
        return [sock.getsockname()[1] for sock in sockets]
    finally:
        for sock in sockets:
            sock.close()


def stop(driver, reader):
    # strace leads its own session (start_new_session) and runs with
    # --kill-on-exit, so killing the group ends tauri-driver, WebKitWebDriver
    # and the desktop app with it. A survivor would keep the pipe open and
    # hang reader.join() until the outer timeout.
    try:
        os.killpg(driver.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    driver.wait()
    reader.join()


while True:
    port, native_port = select_ports()
    driver = subprocess.Popen(
        ['strace', '-f', '--seccomp-bpf', '--kill-on-exit', '-yy', '-e', 'trace=execve,bind,listen', 'tauri-driver',
         '--port', str(port), '--native-port', str(native_port),
         '--native-driver', '/usr/bin/WebKitWebDriver'],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, bufsize=1, start_new_session=True,
    )
    ready = threading.Event()
    ports = set()
    errors = []

    def observe():
        native_pid = None
        for line in driver.stdout:
            sys.stderr.write(line)
            match = re.search(r'^\[pid\s+(\d+)\].*execve\("/usr/bin/WebKitWebDriver"', line)
            if match:
                native_pid = match.group(1)
            match = re.search(r'listen\(.*TCP:\[[^]]*:(\d+)\].*\)\s*=\s*0\b', line)
            if match and int(match.group(1)) in (port, native_port):
                ports.add(int(match.group(1)))
                if ports == {port, native_port}:
                    ready.set()
            if (('EADDRINUSE' in line and ('bind(' in line or 'bind resumed' in line))
                    or 'can not listen to address' in line
                    or (native_pid and re.search(r'^\[pid\s+' + native_pid + r'\].*\+\+\+ (exited|killed)', line))):
                errors.append(line.strip())
                ready.set()
        ready.set()

    reader = threading.Thread(target=observe, daemon=True)
    reader.start()
    ready.wait()
    if errors or ports != {port, native_port}:
        stop(driver, reader)
        print(f"WebDriver bind failed; retrying with fresh ports: {errors}, bound={sorted(ports)}", file=sys.stderr)
        continue
    try:
        env = dict(os.environ, SC_WEBDRIVER_PORT=str(port))
        subprocess.run(['node', '--test', 'ui/test/desktop.spec.ts'], env=env, check=True)
    finally:
        stop(driver, reader)
    break
PYDRIVER
