from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from urllib.error import URLError
from urllib.request import Request, urlopen

from smoke import close, expect, start

BASE = "http://127.0.0.1:4444"


def command(base, path, method="GET", body=None):
    data = None if body is None else json.dumps(body).encode()
    req = Request(base + path, data=data, method=method, headers={"Content-Type": "application/json"})
    with urlopen(req, timeout=45) as response:
        return json.load(response)


def await_driver(driver):
    deadline = time.monotonic() + 30
    while True:
        try:
            command("http://127.0.0.1:4445", "/status")
            command(BASE, "/status")
            return
        except URLError:
            if driver.poll() is not None or time.monotonic() >= deadline:
                raise
            time.sleep(0.05)


def smoke(binary, driver, denied):
    await_driver(driver)
    caps = {"alwaysMatch": {"tauri:options": {"application": binary}}}
    session = command(BASE, "/session", "POST", {"capabilities": caps})["value"]["sessionId"]
    path = f"/session/{session}"
    try:
        assert command(BASE, path + "/execute/sync", "POST", {
            "args": [], "script": "return document.title",
        })["value"] == "Widget Spike"
        create = command(BASE, path + "/execute/async", "POST", {
            "args": [], "script": """
                const done = arguments[arguments.length - 1];
                window.__TAURI__.core.invoke('plugin:sc|call', {
                    op: 'widget.create', input: {name: 'webdriver widget'}
                }).then(done, error => done({invokeError: String(error)}));
            """,
        })["value"]
        print("plugin:sc|call create:", create, flush=True)
        if denied:
            assert "not allowed" in create["invokeError"], create
            print("missing sc:allow-call rejected plugin:sc|call", flush=True)
            return
        assert create["ok"] is True
        get = command(BASE, path + "/execute/async", "POST", {
            "args": [create["data"]["id"]], "script": """
                const done = arguments[arguments.length - 1];
                window.__TAURI__.core.invoke('plugin:sc|call', {
                    op: 'widget.get', input: {id: arguments[0]}
                }).then(done, error => done({invokeError: String(error)}));
            """,
        })["value"]
        raw = command("http://127.0.0.1:43860", "/ops/widget.get", "POST", {"id": create["data"]["id"]})
        assert get == raw, (get, raw)
        print("plugin:sc|call and HTTP returned identical widget.get envelopes", flush=True)
    finally:
        command(BASE, path, "DELETE")


def main():
    with tempfile.TemporaryDirectory(prefix="widget-driver-") as root, ExitStack() as stack:
        binary = str(Path(sys.argv[1]).resolve())
        env = dict(os.environ, SPIKE_ROOT=root, SPIKE_ENDPOINT="tcp:127.0.0.1:43860")
        daemon, lines = start(stack, binary, root, control=True, endpoint=env["SPIKE_ENDPOINT"])
        expect(lines, "listening on")
        driver = subprocess.Popen(["tauri-driver", "--native-driver", "/usr/bin/WebKitWebDriver"], env=env)
        try:
            smoke(binary, driver, "--denied" in sys.argv[2:])
        finally:
            driver.terminate()
            driver.wait(timeout=30)
        close(daemon)
        expect(lines, "HOST_JOIN=Ok(Ok(()))")
        assert daemon.wait(timeout=30) == 0


if __name__ == "__main__":
    main()
