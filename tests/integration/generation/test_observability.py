"""Prepublication contracts for the observability release and publishing kit."""

import importlib.util
import hashlib
import io
import json
import os
import queue
import re
import signal
import shlex
import shutil
import socket
import subprocess
import sys
import tarfile
import tempfile
import threading
import tomllib
import unittest
from pathlib import Path, PureWindowsPath

try:
    from tests.integration.generation.owned_process import (
        FAILURE_GUARD,
        run_generated as run_owned,
        tool_environment,
    )
except ModuleNotFoundError:
    from owned_process import (
        FAILURE_GUARD,
        run_generated as run_owned,
        tool_environment,
    )


def owned_check_output(args, **kwargs):
    return run_owned(args, capture_output=True, check=True, **kwargs).stdout


def without_ui_build_artifacts(files):
    """Drop ignored npm install and Vite outputs from source comparisons."""
    return {
        name: digest
        for name, digest in files.items()
        if "node_modules" not in Path(name).parts
        and Path(name).parts != ("ui", "package-lock.json")
        and not (Path(name).parts[:2] == ("ui", "dist"))
    }


def capture_until_eof(source, output, expected, readiness):
    """Copy the owned pipe until EOF and report the exact bound line or EOF."""
    found = False
    try:
        for line in source:
            output.write(line)
            if not found and line.rstrip(b"\r\n") == expected:
                found = True
                readiness.put(True)
    except OSError as error:
        if not found:
            readiness.put(error)
    finally:
        if not found:
            readiness.put(False)


class ReadinessPipeTests(unittest.TestCase):
    def test_bound_line_and_eof_are_reported_with_captured_output(self):
        for data, expected_result in (
            (b"before\nlistening on uds:socket\nafter\n", True),
            (b"startup failed\n", False),
        ):
            with self.subTest(data=data):
                captured = io.BytesIO()
                readiness = queue.Queue()
                capture_until_eof(
                    io.BytesIO(data), captured, b"listening on uds:socket", readiness
                )
                self.assertEqual(readiness.get_nowait(), expected_result)
                self.assertEqual(captured.getvalue(), data)

    def test_bound_line_arrives_before_pipe_eof(self):
        read_fd, write_fd = os.pipe()
        captured = io.BytesIO()
        readiness = queue.Queue()
        with (
            os.fdopen(read_fd, "rb") as source,
            os.fdopen(write_fd, "wb", buffering=0) as writer,
        ):
            reader = threading.Thread(
                target=capture_until_eof,
                args=(source, captured, b"listening on uds:socket", readiness),
            )
            reader.start()
            try:
                writer.write(b"listening on uds:socket\n")
                self.assertIs(readiness.get(timeout=FAILURE_GUARD), True)
                writer.write(b"after bound\n")
            finally:
                writer.close()
                reader.join(timeout=FAILURE_GUARD)
            self.assertFalse(reader.is_alive())
        self.assertEqual(captured.getvalue(), b"listening on uds:socket\nafter bound\n")


ROOT = Path(__file__).resolve().parents[3]
SIGNAL_MARKERS = {
    "SC_RUNTIME_GHA_EPHEMERAL_SIGNAL_TEST": "1",
    "GITHUB_ACTIONS": "true",
    "RUNNER_ENVIRONMENT": "github-hosted",
}


def signal_test_enabled(environment):
    if not environment.get("SC_RUNTIME_GHA_EPHEMERAL_SIGNAL_TEST"):
        return False
    if any(environment.get(key) != value for key, value in SIGNAL_MARKERS.items()):
        raise ValueError(
            "signal test requires all isolated GitHub-hosted runner markers"
        )
    return True


class GeneratedObservabilityIntegration(unittest.TestCase):
    _generated_fixture = None

    @classmethod
    def generated_app(cls):
        # These assertions only run generated tests; they do not edit source.
        # unittest runs this class sequentially. No-edits and wizard proofs
        # intentionally generate their own independent projects.
        if cls._generated_fixture is not None:
            return cls._generated_fixture
        temp = tempfile.TemporaryDirectory(prefix="sc-runtime-generated-test-")
        cls.addClassCleanup(temp.cleanup)
        app = Path(temp.name) / "app"
        run_owned(
            ["just", "new", str(app), "--var-file", "wizard/fixtures/sqlite-mcp.json"],
            cwd=ROOT,
            env=dict(os.environ),
            check=True,
            timeout=1800,
            stdin=subprocess.DEVNULL,
        )
        manifest = tomllib.loads((app / "crates/daemon/Cargo.toml").read_text())
        cls._generated_fixture = app, manifest["package"]["name"]
        cls.addClassCleanup(setattr, cls, "_generated_fixture", None)
        return cls._generated_fixture

    def test_host_architecture_file_does_not_break_generation(self):
        real_just = shutil.which("just")
        self.assertIsNotNone(real_just)
        with tempfile.TemporaryDirectory(prefix="sc-runtime-host-doc-") as temp:
            root = Path(temp)
            parent = root / "parent"
            (parent / "docs").mkdir(parents=True)
            (parent / "docs" / "architecture.md").write_text(
                "# Host architecture\n", encoding="utf-8"
            )
            app = parent / "app"
            result = run_owned(
                [
                    real_just,
                    "new",
                    str(app),
                    "--var-file",
                    "wizard/fixtures/sqlite-mcp.json",
                ],
                cwd=ROOT,
                env=dict(os.environ),
                check=False,
                timeout=1800,
                stdin=subprocess.DEVNULL,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertTrue((app / "crates/daemon/Cargo.toml").is_file())

    def run_generated_test(
        self, app, package, target, name, *, monty=False, ignored=False
    ):
        cargo = ["cargo", "+1.98.1"] if monty else ["cargo"]
        result = run_owned(
            [
                *cargo,
                "test",
                "-p",
                package,
                *target,
                name,
                "--",
                "--exact",
                *(["--ignored"] if ignored else []),
            ],
            cwd=app,
            env=dict(os.environ),
            check=False,
            timeout=900,
            stdin=subprocess.DEVNULL,
            text=True,
            capture_output=True,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("running 1 test", result.stdout, result.stdout + result.stderr)
        self.assertIn(
            "test result: ok. 1 passed", result.stdout, result.stdout + result.stderr
        )

    def test_observability(self):
        app, package = self.generated_app()
        self.run_generated_test(
            app,
            package,
            ["--test", "observability"],
            "production_http_writes_jsonl_and_releases_handles",
        )

    def test_agent_error_inventory_covers_startup_and_shutdown(self):
        app, package = self.generated_app()
        self.run_generated_test(
            app,
            package,
            ["--lib"],
            "composition::startup_tests::observability_shutdown_failure_remains_visible_with_or_without_primary",
        )
        self.run_generated_test(
            app,
            package,
            ["--bin", "widget-app-daemon"],
            "tests::config_startup_uses_each_library_code_once",
        )
        self.run_generated_test(
            app,
            package,
            ["--bin", "widget-app-daemon"],
            "tests::runtime_failure_before_stores_releases_handles_without_waiting_for_worker",
        )

        self.run_generated_test(
            app,
            package,
            ["--bin", "widget-app-daemon"],
            "tests::lock_loser_does_not_open_database",
        )

    def test_pr_fixture_matrix_one_entry_per_fixture(self):
        workflow = (ROOT / ".github/workflows/template.yml").read_text()
        fixtures = sorted(p.name for p in (ROOT / "wizard/fixtures").glob("*.json"))
        self.assertTrue(fixtures)
        self.assertIn('pathlib.Path("wizard/fixtures").glob("*.json")', workflow)
        self.assertIn(
            "fixture: ${{ fromJson(needs.fixtures.outputs.names) }}", workflow
        )
        self.assertIn("wizard/fixtures/${{ matrix.fixture }}", workflow)
        actual = json.loads(
            owned_check_output(
                [
                    sys.executable,
                    "-c",
                    'import json, pathlib; print(json.dumps(sorted(path.name for path in pathlib.Path("wizard/fixtures").glob("*.json"))))',
                ],
                cwd=ROOT,
                text=True,
                timeout=FAILURE_GUARD,
            )
        )
        self.assertEqual(actual, fixtures)
        self.assertEqual(len(actual), len(set(actual)))
        self.assertIn("sqlite-mcp.json", fixtures)

    def test_generated_ui_test_workflows_export_node_path(self):
        fixture_workflow = (ROOT / ".github/workflows/template.yml").read_text()
        fixture_job = fixture_workflow.split("  generate:\n", 1)[1].split(
            "  plain-cargo-generate:\n", 1
        )[0]
        self.assertIn("Install Node for UI fixtures", fixture_job)
        for name in ("Install Node for UI fixtures", "Set UI node path"):
            step = fixture_job.split(f"      - name: {name}\n", 1)[1].split(
                "      - name:", 1
            )[0]
            self.assertIn("if: steps.fixture-ui.outputs.ui != 'none'", step)
        selector = fixture_job.split("      - name: Read fixture UI mode\n", 1)[
            1
        ].split("      - name:", 1)[0]
        script = "\n".join(
            line[10:] for line in selector.split("        run: |\n", 1)[1].splitlines()
        )
        for fixture, expected in (
            ("sqlite-ai.json", "web"),
            ("sqlite-no-mcp.json", "none"),
            ("sqlite-ui-desktop.json", "web-desktop"),
        ):
            with self.subTest(fixture=fixture), tempfile.TemporaryDirectory() as temp:
                output = Path(temp) / "output"
                run_owned(
                    ["bash", "-e", "-c", script],
                    cwd=ROOT,
                    env=tool_environment()
                    | {"FIXTURE": fixture, "GITHUB_OUTPUT": str(output)},
                    check=True,
                    timeout=FAILURE_GUARD,
                )
                self.assertEqual(output.read_text(), f"ui={expected}\n")
        self.assertIn(
            'echo "SC_UI_NODE=$(command -v node)" >> "$GITHUB_ENV"', fixture_job
        )

        generated_workflow = (ROOT / "template/.github/workflows/ci.yml").read_text()
        test_step = generated_workflow.split("      - name: Test\n", 1)[1].split(
            "      - name: Audit\n", 1
        )[0]
        self.assertIn("if [[ -f ui/package.json ]]", test_step)
        self.assertIn('export SC_UI_NODE="$(command -v node)"', test_step)

    def test_sqlite_ui_mcp_no_edits_sequence(self):
        real_just = shutil.which("just")
        self.assertIsNotNone(real_just)
        with tempfile.TemporaryDirectory(prefix="sc-runtime-no-edits-") as temp:
            root = Path(temp)
            app = root / "app"
            wrapper_dir = root / "bin"
            wrapper_dir.mkdir()
            helper = ROOT / "tests/integration/generation/snapshot_just.py"
            if os.name == "nt":
                wrapper = wrapper_dir / "just.cmd"
                wrapper.write_text(f'@"{sys.executable}" "{helper}" %*\r\n')
            else:
                wrapper = wrapper_dir / "just"
                wrapper.write_text(
                    f'#!/bin/sh\nexec {shlex.quote(sys.executable)} {shlex.quote(str(helper))} "$@"\n'
                )
                wrapper.chmod(0o755)
            log = root / "snapshots.jsonl"
            env = {
                **os.environ,
                "PATH": str(wrapper_dir) + os.pathsep + os.environ.get("PATH", ""),
                "SC_TEST_REAL_JUST": real_just,
                "SC_TEST_SNAPSHOT_LOG": str(log),
            }
            run_owned(
                [
                    real_just,
                    "new",
                    str(app),
                    "--var-file",
                    "wizard/fixtures/sqlite-ui-web.json",
                ],
                cwd=ROOT,
                env=env,
                check=True,
                timeout=1800,
                stdin=subprocess.DEVNULL,
            )
            records = [json.loads(line) for line in log.read_text().splitlines()]
            self.assertEqual(
                [record["recipe"] for record in records],
                [
                    [name]
                    for name in (
                        "tbls-install",
                        "setup",
                        "lint",
                        "ui-install",
                        "ui-types",
                        "ui-build",
                        "schema-check",
                        "test",
                        "build-cli",
                        "build-daemon",
                    )
                ],
            )
            baseline = records[1]["before"]
            self.assertTrue(baseline)
            tbls = str(Path("tools") / "bin" / "tbls")
            self.assertEqual(records[0]["before"], baseline)
            self.assertEqual(set(records[0]["after"]) - set(baseline), {tbls})
            self.assertEqual(
                {
                    name: digest
                    for name, digest in records[0]["after"].items()
                    if name != tbls
                },
                baseline,
            )
            setup_files = {
                "Cargo.lock",
                str(Path("api") / "openapi.json"),
                str(Path("api") / "mcp-tools.json"),
                tbls,
            }
            after_setup = records[1]["after"]
            self.assertTrue(setup_files.isdisjoint(baseline))
            self.assertEqual(set(after_setup) - set(baseline), setup_files)
            self.assertEqual(
                {
                    name: digest
                    for name, digest in after_setup.items()
                    if name not in setup_files
                },
                baseline,
            )
            for moment in ("before", "after"):
                self.assertEqual(records[2][moment], after_setup, records[2]["recipe"])
            ui_installed = records[3]["after"]
            self.assertEqual(records[3]["before"], after_setup)
            self.assertIn("ui/node_modules/.package-lock.json", ui_installed)
            self.assertIn("ui/package-lock.json", ui_installed)
            ui_typed = records[4]["after"]
            self.assertEqual(records[4]["before"], ui_installed)
            self.assertIn("ui/src/api/types.ts", ui_typed)
            ui_built_raw = records[5]["after"]
            ui_built = without_ui_build_artifacts(ui_built_raw)
            self.assertEqual(records[5]["before"], ui_installed)
            self.assertIn("ui/src/api/types.ts", ui_built)
            self.assertIn("ui/dist/index.html", ui_built_raw)
            # The outer test recipe starts before its nested UI build. From
            # schema-check onward, the generated source must stay byte-identical.
            self.assertEqual(records[7]["before"], after_setup)
            self.assertEqual(without_ui_build_artifacts(records[7]["after"]), ui_built)
            for record in (records[6], *records[8:]):
                for moment in ("before", "after"):
                    self.assertEqual(
                        ui_built,
                        without_ui_build_artifacts(record[moment]),
                        record["recipe"],
                    )

    def test_signal_guard_refuses_partial_markers(self):
        self.assertFalse(signal_test_enabled({}))
        self.assertFalse(signal_test_enabled({"GITHUB_ACTIONS": "true"}))
        for key in SIGNAL_MARKERS:
            partial = dict(SIGNAL_MARKERS)
            if key == "SC_RUNTIME_GHA_EPHEMERAL_SIGNAL_TEST":
                partial[key] = "wrong"
            else:
                del partial[key]
            with self.subTest(missing=key), self.assertRaises(ValueError):
                signal_test_enabled(partial)
        self.assertTrue(signal_test_enabled(SIGNAL_MARKERS))

    def test_signal_shutdown_isolated_ci(self):
        if not signal_test_enabled(os.environ):
            self.skipTest("real signals require the dedicated GitHub-hosted job")
        import fcntl

        with tempfile.TemporaryDirectory(prefix="sc-runtime-lifecycle-") as temp:
            root = Path(temp)
            app = root / "app"
            run_owned(
                [
                    "just",
                    "new",
                    str(app),
                    "--var-file",
                    "wizard/fixtures/sqlite-mcp.json",
                ],
                cwd=ROOT,
                env=dict(os.environ),
                check=True,
                timeout=1800,
                stdin=subprocess.DEVNULL,
            )

            def build_executable(command, cwd, name):
                result = run_owned(
                    [*command, "--message-format=json"],
                    cwd=cwd,
                    env=dict(os.environ),
                    check=True,
                    timeout=900,
                    stdin=subprocess.DEVNULL,
                    text=True,
                    capture_output=True,
                )
                executables = [
                    message["executable"]
                    for line in result.stdout.splitlines()
                    if (message := json.loads(line)).get("reason")
                    == "compiler-artifact"
                    and message.get("target", {}).get("name") == name
                    and message.get("executable")
                ]
                self.assertEqual(len(executables), 1, result.stdout + result.stderr)
                return Path(executables[0])

            binary = build_executable(
                ["cargo", "build", "-p", "widget-app-daemon"],
                app,
                "widget-app-daemon",
            )
            # Deserialize every output line with the actual released LogEvent type.
            parser = root / "log-event-parser"
            (parser / "src").mkdir(parents=True)
            (parser / "Cargo.toml").write_text(
                '[package]\nname = "log-event-parser"\nversion = "0.0.0"\nedition = "2024"\n'
                '[dependencies]\nsc-observability-types = "=1.5.0"\nserde_json = "1"\n'
            )
            (parser / "src/main.rs").write_text(
                "use std::io::{self, BufRead};\n"
                "fn main() { for line in io::stdin().lock().lines() { "
                "let line = line.unwrap(); let _: sc_observability_types::LogEvent = "
                'serde_json::from_str(&line).expect("canonical LogEvent"); } }\n'
            )
            parser_binary = build_executable(
                ["cargo", "build", "--manifest-path", str(parser / "Cargo.toml")],
                parser,
                "log-event-parser",
            )
            self.assertTrue(binary.is_file(), str(binary))
            for sig in (signal.SIGINT, signal.SIGTERM):
                with self.subTest(signal=sig.name):
                    runtime = root / sig.name
                    runtime.mkdir()
                    (runtime / "config").mkdir()
                    shutil.copytree(app / "scripts", runtime / "scripts")
                    config = json.loads((app / "config/default.json").read_text())
                    config["instance_root"] = str(runtime)
                    config["logging"] = {
                        "enableConsoleSink": False,
                        "enableFileSink": True,
                        "logRoot": str(runtime),
                    }
                    (runtime / "config/default.json").write_text(json.dumps(config))
                    sock = runtime / "daemon.sock"
                    output = runtime / "daemon-output.txt"
                    with output.open("wb", buffering=0) as stream:
                        child = subprocess.Popen(
                            [str(binary)],
                            cwd=runtime,
                            env=tool_environment(),
                            stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE,
                            stderr=stream,
                        )
                        readiness = queue.Queue()
                        reader = threading.Thread(
                            target=capture_until_eof,
                            args=(
                                child.stdout,
                                stream,
                                f"listening on uds:{sock}".encode(),
                                readiness,
                            ),
                        )
                        reader.start()
                        try:
                            try:
                                bound = readiness.get(timeout=FAILURE_GUARD)
                            except queue.Empty:
                                self.fail(
                                    f"HANG waiting for bound line: {output.read_text(errors='replace')}"
                                )
                            self.assertIs(
                                bound,
                                True,
                                f"daemon exited before bound: {bound!r}; {output.read_text(errors='replace')}",
                            )
                            # Keep the health assertion after the bound signal. The
                            # socket read waits for the server, with only a hang guard.
                            with socket.socket(
                                socket.AF_UNIX, socket.SOCK_STREAM
                            ) as client:
                                client.settimeout(FAILURE_GUARD)
                                client.connect(str(sock))
                                client.sendall(
                                    b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
                                )
                                response = b""
                                while b"\r\n" not in response:
                                    chunk = client.recv(4096)
                                    if not chunk:
                                        break
                                    response += chunk
                            self.assertIn(b" 200 ", response.split(b"\r\n", 1)[0])
                            for lock in (
                                runtime / "daemon.lock",
                                Path(str(sock) + ".lock"),
                            ):
                                self.assertTrue(lock.is_file(), str(lock))
                                with lock.open("r+") as lock_file:
                                    with self.assertRaises(
                                        BlockingIOError, msg=str(lock)
                                    ):
                                        fcntl.flock(
                                            lock_file, fcntl.LOCK_EX | fcntl.LOCK_NB
                                        )
                            child.send_signal(sig)
                            self.assertEqual(
                                child.wait(timeout=FAILURE_GUARD),
                                0,
                                output.read_text(errors="replace"),
                            )
                        finally:
                            if child.poll() is None:
                                child.kill()
                                child.wait(timeout=FAILURE_GUARD)
                            reader.join(timeout=FAILURE_GUARD)
                            self.assertFalse(
                                reader.is_alive(),
                                f"HANG draining daemon output: {output.read_text(errors='replace')}",
                            )
                            child.stdout.close()
                    self.assertFalse(sock.exists(), "socket was not removed")
                    for lock in (runtime / "daemon.lock", Path(str(sock) + ".lock")):
                        self.assertTrue(lock.is_file(), str(lock))
                        with lock.open("r+") as lock_file:
                            fcntl.flock(lock_file, fcntl.LOCK_EX | fcntl.LOCK_NB)
                            fcntl.flock(lock_file, fcntl.LOCK_UN)
                    logs = list((runtime / "logs").glob("*.jsonl"))
                    self.assertEqual(len(logs), 1, str(logs))
                    with logs[0].open("rb") as log_input:
                        run_owned(
                            [str(parser_binary)],
                            stdin=log_input,
                            check=True,
                            timeout=FAILURE_GUARD,
                        )
                    events = [
                        json.loads(line) for line in logs[0].read_text().splitlines()
                    ]
                    self.assertTrue(events)
                    self.assertEqual(
                        {event["service"] for event in events}, {"widget-app"}
                    )
                    self.assertTrue(
                        any(
                            event["target"] == "http.server"
                            and event["action"].startswith("request.")
                            for event in events
                        ),
                        events,
                    )

    @unittest.skipUnless(
        os.environ.get("SC_RUNTIME_REGISTRY_PROOF") == "1",
        "registry proof runs after the authorized publication",
    )
    def test_release_mode_uses_registry(self):
        run_owned(
            [sys.executable, "scripts/check_observability_release.py"],
            cwd=ROOT,
            check=True,
            timeout=FAILURE_GUARD,
            stdin=subprocess.DEVNULL,
        )
        with tempfile.TemporaryDirectory(prefix="sc-runtime-registry-proof-") as temp:
            app = Path(temp) / "app"
            run_owned(
                [
                    sys.executable,
                    "scripts/new_project.py",
                    str(app),
                    "--var-file",
                    "wizard/fixtures/sqlite-mcp.json",
                    "--release",
                ],
                cwd=ROOT,
                env=dict(os.environ),
                check=True,
                timeout=1800,
                stdin=subprocess.DEVNULL,
            )
            manifest = tomllib.loads((app / "Cargo.toml").read_text())
            self.assertNotIn("patch", manifest)
            package = tomllib.loads((app / "crates/daemon/Cargo.toml").read_text())[
                "package"
            ]["name"]
            metadata = json.loads(
                owned_check_output(
                    [
                        "cargo",
                        "+1.98.1",
                        "metadata",
                        "--all-features",
                        "--format-version",
                        "1",
                    ],
                    cwd=app,
                    env=dict(os.environ),
                    text=True,
                    timeout=900,
                    stdin=subprocess.DEVNULL,
                )
            )
            expected = {
                "sc-config",
                "sc-transport",
                "sc-command",
                "sc-runtime",
                "sc-storage",
                "sc-runtime-db-sqlite",
                "sc-observability",
                "sc-observability-types",
            }
            packages = [p for p in metadata["packages"] if p["name"] in expected]
            self.assertEqual({p["name"] for p in packages}, expected)
            for item in packages:
                self.assertTrue((item["source"] or "").startswith("registry+"), item)
                expected_version = (
                    "1.5.0"
                    if item["name"].startswith("sc-observability")
                    else tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"][
                        "package"
                    ]["version"]
                )
                self.assertEqual(item["version"], expected_version)
            run_owned(
                ["cargo", "+1.98.1", "test", "-p", package],
                cwd=app,
                env=dict(os.environ),
                check=True,
                timeout=900,
                stdin=subprocess.DEVNULL,
            )

    def test_pinned_publish_kit_inventory(self):
        pin = tomllib.loads((ROOT / "release/sc-publish-pin.toml").read_text())[
            "sc-publish"
        ]
        self.assertEqual(pin["repository"], "https://github.com/randlee/sc-publish")
        self.assertRegex(pin["revision"], r"^[0-9a-f]{40}$")
        declared = json.loads(
            (ROOT / "release/sc-publish-consumer-input.json").read_text()
        )["crates"]
        rendered = tomllib.loads((ROOT / "release/publish-artifacts.toml").read_text())[
            "crates"
        ]
        expected = {crate["package"]: True for crate in declared}
        self.assertEqual(
            [
                crate["package"]
                for crate in sorted(declared, key=lambda item: item["publish_order"])
            ],
            [
                "sc-config",
                "sc-transport",
                "sc-command",
                "sc-runtime",
                "sc-record-attr",
                "sc-storage",
                "sc-runtime-db-sqlite",
                "sc-runtime-db-sqlx",
                "sc-invoke",
                "monty-invoke",
                "sc-cron",
                "sc-runtime-desktop",
                "sc-script",
                "sc-ai",
            ],
        )
        for crates in (declared, rendered):
            self.assertEqual(len(crates), len(expected))
            self.assertEqual(
                {
                    crate["package"]: (
                        crate["publish"] and crate["verify_registry_visibility"]
                    )
                    for crate in crates
                },
                expected,
            )
        temp = tempfile.TemporaryDirectory(prefix="sc-publish-inventory-")
        self.addCleanup(temp.cleanup)
        checkout = Path(temp.name)
        fixture_root = ROOT / "tests/fixtures/sc_publish"
        fixture = json.loads(
            (fixture_root / "manifest.json").read_text(encoding="utf-8")
        )
        self.assertEqual(fixture["repository"], pin["repository"])
        self.assertEqual(fixture["revision"], pin["revision"])
        archive = fixture_root / fixture["archive"]
        self.assertEqual(
            hashlib.sha256(archive.read_bytes()).hexdigest(), fixture["sha256"]
        )
        with tarfile.open(archive) as source:
            self.assertEqual(source.pax_headers.get("comment"), pin["revision"])
            source.extractall(checkout, filter="data")
        installer = checkout / "plugins/sc-publish/install.py"
        spec = importlib.util.spec_from_file_location(
            "pinned_publish_installer", installer
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        copies = module.install_inventory(ROOT)
        paths = [relative for _, relative in copies] + list(module.TEMPLATES.values())
        self.assertEqual(len(paths), 112)
        self.assertEqual(len(paths), len(set(paths)))
        for path in paths:
            self.assertFalse(
                path.is_absolute() or ".." in path.parts or "\\" in str(path)
            )
            self.assertFalse(PureWindowsPath(str(path)).drive)
            self.assertNotEqual(path.parts[:2], ("docs", "sprints"))
            current = ROOT
            for part in path.parts:
                current = current / part
                self.assertFalse(current.is_symlink(), str(path))
            self.assertTrue(current.is_file(), str(path))
        for source, relative in copies:
            self.assertFalse(source.is_symlink(), str(source))
            self.assertEqual(
                source.read_bytes(), (ROOT / relative).read_bytes(), str(relative)
            )

    def test_release_contract_sources(self):
        manifest = tomllib.loads((ROOT / "template/Cargo.toml").read_text())
        dependencies = manifest["workspace"]["dependencies"]
        for name in (
            "sc-config",
            "sc-transport",
            "sc-command",
            "sc-runtime",
            "sc-storage",
            "sc-runtime-db-sqlite",
        ):
            self.assertNotIn("path", dependencies[name])
        for name in ("sc-observability", "sc-observability-types"):
            self.assertEqual(dependencies[name]["version"], "=1.5.0")
            self.assertNotIn("path", dependencies[name])
        self.assertNotIn("patch", manifest)
        consumer = json.loads(
            (ROOT / "release/sc-publish-consumer-input.json").read_text()
        )
        crates = sorted(
            (c for c in consumer["crates"] if c["publish"]),
            key=lambda c: c["publish_order"],
        )
        rendered = tomllib.loads((ROOT / "release/publish-artifacts.toml").read_text())[
            "crates"
        ]
        rendered_published = sorted(
            (c for c in rendered if c["publish"]), key=lambda c: c["publish_order"]
        )
        self.assertEqual(
            [c["package"] for c in crates],
            [c["package"] for c in rendered_published],
        )
        self.assertEqual(
            [c["publish_order"] for c in crates], list(range(1, len(crates) + 1))
        )
        self.assertEqual(len(crates), 14)
        checks = {c["id"]: c["run"] for c in consumer["preflight_checks"]}
        self.assertEqual(
            checks["observability-registry-only"],
            "python3 scripts/check_observability_release.py",
        )
        self.assertEqual(
            checks["release-contract-sources"],
            "bash scripts/check_release_contract_sources.sh",
        )
        self.assertEqual(
            checks["publish-list"],
            "python3 .github/scripts/check_publish_plan.py "
            "--manifest release/publish-artifacts.toml --workspace-toml Cargo.toml",
        )
        contract_runner = (
            ROOT / "scripts/check_release_contract_sources.py"
        ).read_text()
        self.assertIn("requirements-generation.txt", contract_runner)
        self.assertIn(
            "GeneratedObservabilityIntegration.test_release_contract_sources",
            contract_runner,
        )
        benchmark_command = shlex.split(checks["benchmark-pass"])
        self.assertEqual(
            benchmark_command,
            [
                "bash",
                "scripts/with_sc_compose.sh",
                "python3",
                "scripts/check_benchmark_tag.py",
                "--tag",
                "benchmark-v0.11.0",
            ],
        )
        rendered_checks = tomllib.loads(
            (ROOT / "release/publish-preflight.toml").read_text()
        )["checks"]
        benchmark = next(
            check for check in rendered_checks if check["id"] == "benchmark-pass"
        )
        self.assertNotIn("tag", benchmark)
        self.assertEqual(shlex.split(benchmark["run"]), benchmark_command)
        self.assertEqual(
            checks["benchmark-pass"],
            next(
                check["run"]
                for check in rendered_checks
                if check["id"] == "benchmark-pass"
            ),
        )
        preflight = consumer["preflight_checks"]
        self.assertLess(
            next(
                i
                for i, check in enumerate(preflight)
                if check["id"] == "observability-registry-only"
            ),
            next(
                i
                for i, check in enumerate(preflight)
                if check["id"] == "release-contract-sources"
            ),
        )
        self.assertFalse(
            any(
                "test_release_mode_uses_registry" in check["run"] for check in preflight
            ),
            "postpublication proof cannot block the publication preflight",
        )
        command = (
            "SC_RUNTIME_REGISTRY_PROOF=1 python3 -m unittest "
            "tests.integration.generation.test_observability.GeneratedObservabilityIntegration.test_release_mode_uses_registry"
        )
        guide = (ROOT / "docs/development/sc-publish.md").read_text()
        self.assertIn("after all eight Rust crate publications", guide)
        self.assertLess(
            guide.index("after all eight Rust crate publications"), guide.index(command)
        )
        plan = (
            ROOT
            / "docs/plans/phase-b/sprint-b-18-template-observability-integration.md"
        ).read_text()
        self.assertLess(
            plan.index("Deferred release validation (`run-h0h`)"), plan.index(command)
        )
        run_owned(
            [
                sys.executable,
                "-m",
                "unittest",
                "tests.integration.generation.test_driver.DriverTests.test_release_mode_skips_the_patch",
            ],
            cwd=ROOT,
            check=True,
            timeout=FAILURE_GUARD,
        )
