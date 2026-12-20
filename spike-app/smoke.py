import argparse
from contextlib import ExitStack
import fcntl
import json
import os
from pathlib import Path
import queue
import signal
import subprocess
import tempfile
import threading
from urllib.request import urlopen


def start(stack, binary, root, control=False, endpoint="tcp:127.0.0.1:43859"):
    env = dict(os.environ, SPIKE_ROOT=str(root), SPIKE_ENDPOINT=endpoint)
    if control:
        env["SPIKE_STDIN_CLOSE"] = "1"
    app = subprocess.Popen(
        [binary], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT, text=True, bufsize=1,
    )

    def reap():
        if app.poll() is None:
            app.kill()
        app.wait()

    stack.callback(reap)
    lines = queue.Queue()

    def drain():
        for line in app.stdout:
            print(f"{app.pid}: {line.rstrip()}", flush=True)
            lines.put(line)
        lines.put(None)

    threading.Thread(target=drain, daemon=True).start()
    return app, lines


def expect(lines, marker):
    while True:
        line = lines.get(timeout=30)
        assert line is not None, f"process exited before {marker}"
        if marker in line:
            return


def healthy():
    with urlopen("http://127.0.0.1:43859/health", timeout=10) as response:
        assert json.load(response)["ok"] is True


def lock_state(root, held):
    with (Path(root) / "daemon.lock").open("rb") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            assert held, "daemon.lock is still held"
        else:
            assert not held, "running daemon does not hold daemon.lock"


def close(app):
    app.stdin.write("close\n")
    app.stdin.flush()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    binary = args.binary.resolve()
    with tempfile.TemporaryDirectory(prefix="widget-spike-") as root, ExitStack() as stack:
        host, host_lines = start(stack, binary, root, control=True)
        expect(host_lines, "listening on")
        healthy()
        lock_state(root, held=True)
        attached, attached_lines = start(stack, binary, root, control=True)
        expect(attached_lines, "ATTACHED")
        close(attached)
        assert attached.wait(timeout=30) == 0
        healthy()
        print("attached app exited and original daemon is still healthy", flush=True)

        close(host)
        expect(host_lines, "HOST_JOIN=Ok(Ok(()))")
        assert host.wait(timeout=30) == 0
        lock_state(root, held=False)

        restarted, restart_lines = start(stack, binary, root)
        expect(restart_lines, "listening on")
        healthy()
        lock_state(root, held=True)
        print("replacement daemon bound the same endpoint and held the same root lock", flush=True)

        restarted.send_signal(signal.SIGINT)
        expect(restart_lines, "HOST_JOIN=Ok(Ok(()))")
        assert restarted.wait(timeout=30) == 0
        lock_state(root, held=False)
        print("SIGINT closed the shell after daemon run returned Ok", flush=True)


if __name__ == "__main__":
    main()
