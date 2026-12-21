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


def main():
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


if __name__ == '__main__':
    main()
