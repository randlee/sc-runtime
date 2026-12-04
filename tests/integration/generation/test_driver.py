"""Driver failures match the generation error inventory."""

import json
import os
import stat
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from importlib.util import module_from_spec, spec_from_file_location
from io import StringIO
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
DRIVER = ROOT / "scripts" / "new_project.py"
DASH = "—"
# A failure-only guard for subprocess tests; the longest stubbed flow launches 11 processes.
SUBPROCESS_HANG_GUARD_SECONDS = 120

INVENTORY = {
    "GEN.SCHEMA_INVALID": (
        "answers fail wizard/answers.schema.json",
        "fix the file; cargo is not called; the destination is not created",
    ),
    "APP.INVALID_NAME": (
        "name fails the project-name pattern in wizard/answers.schema.json",
        "fix the name to that pattern; the destination is not created",
    ),
    "GEN.TOOL_MISSING": (
        "SC_COMPOSE unset and sc-compose not on PATH",
        "set SC_COMPOSE or install sc-compose on PATH; cargo generate does not run",
    ),
    "GEN.DEST_CONFLICT": (
        "the destination path exists",
        "choose an absent path",
    ),
}


def write_script(directory: Path, name: str, body: str) -> None:
    path = directory / name
    path.write_text(body, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IEXEC)


class ControlledTools:
    """Synchronous stand-ins for external tools on successful driver paths."""

    def __init__(self, log: Path):
        self.log = log

    def __call__(self, argv, **kwargs):
        argv = [str(part) for part in argv]
        if argv[:3] == ["cargo", "generate", "--version"]:
            self.record("cargo", argv[1:])
            return subprocess.CompletedProcess(argv, 0, "cargo-generate 0.25.1\n", "")
        if argv[:2] == ["cargo", "generate"]:
            self.record("cargo", argv[1:])
            dest = Path(argv[argv.index("--destination") + 1])
            dest.mkdir(exist_ok=True)
            (dest / "Cargo.toml").write_text('name = "app"\n', encoding="utf-8")
            for name in ("AGENTS.md.j2", "CLAUDE.md.j2"):
                (dest / name).write_text("j2\n", encoding="utf-8")
            return subprocess.CompletedProcess(argv, 0, "", "")
        if argv[:2] == ["cargo", "fmt"]:
            self.record("cargo", argv[1:])
            return subprocess.CompletedProcess(argv, 0, "", "")
        if Path(argv[0]).name in ("preferred", "sc-compose"):
            self.record(Path(argv[0]).name, argv[1:])
            output = Path(argv[argv.index("--output") + 1])
            output.write_text("rendered\n", encoding="utf-8")
            return subprocess.CompletedProcess(argv, 0, "", "")
        if argv[0] == "just":
            self.record("just", argv[1:])
            return subprocess.CompletedProcess(argv, 0, f"step-output {argv[1]}\n", "")
        raise AssertionError(f"unexpected driver command: {argv!r}")

    def record(self, name, args):
        with self.log.open("a", encoding="utf-8") as log:
            log.write(f"{name} {' '.join(args)}\n")


class DriverTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.log = self.root / "log"
        self.answers = self.root / "answers.json"
        self.dest = self.root / "app"
        self.base = {
            "project_name": "widget-app",
            "db": "sqlite",
            "mcp": True,
            "licence": "MIT",
        }

    def save(self, answers):
        self.answers.write_text(json.dumps(answers), encoding="utf-8")

    def stub(self, name: str, body: str):
        write_script(self.bin, name, body)

    def install_success_stubs(self):
        log = self.log
        self.stub(
            "cargo",
            f"""#!/bin/sh
echo "cargo $*" >> "{log}"
if [ "$1" = "generate" ] && [ "$2" = "--version" ]; then
  echo "cargo-generate 0.25.1"
  exit 0
fi
dest=""
prev=""
for arg in "$@"; do
  if [ "$prev" = "--destination" ]; then
    dest="$arg"
  fi
  prev="$arg"
done
if [ -n "$dest" ]; then
  mkdir -p "$dest"
  printf 'name = "app"\\n' > "$dest/Cargo.toml"
  printf 'j2\\n' > "$dest/AGENTS.md.j2"
  printf 'j2\\n' > "$dest/CLAUDE.md.j2"
fi
exit 0
""",
        )
        self.stub(
            "sc-compose",
            f"""#!/bin/sh
echo "sc-compose $*" >> "{log}"
prev=""
for arg in "$@"; do
  if [ "$prev" = "--output" ]; then
    printf 'rendered\\n' > "$arg"
  fi
  prev="$arg"
done
exit 0
""",
        )
        self.stub(
            "just",
            f"""#!/bin/sh
echo "just $1" >> "{log}"
echo "step-output $1"
exit 0
""",
        )
        self.stub(
            "wyvern",
            f"""#!/bin/sh
echo "wyvern $*" >> "{log}"
exit 0
""",
        )

    def command_env(self, extra_env=None, path=None):
        env = {
            key: os.environ[key]
            for key in (
                "HOME",
                "USER",
                "LANG",
                "LC_ALL",
                "LC_CTYPE",
                "SYSTEMROOT",
                "SystemRoot",
                "COMSPEC",
                "USERPROFILE",
                "WINDIR",
                "TMP",
                "TEMP",
            )
            if key in os.environ
        }
        env["PATH"] = str(self.bin) if path is None else path
        env["TMPDIR"] = str(self.root)
        env["STUB_LOG"] = str(self.log)
        if extra_env:
            env.update(extra_env)
        return env

    def invoke(self, extra_env=None, answers=None, path=None, dest_name="app"):
        if answers is None:
            answers = self.base
        self.dest = self.root / dest_name
        self.save(answers)
        try:
            return subprocess.run(
                [sys.executable, str(DRIVER), str(self.dest), "--var-file", str(self.answers)],
                cwd=ROOT,
                env=self.command_env(extra_env, path),
                stdin=subprocess.DEVNULL,
                text=True,
                capture_output=True,
                check=False,
                timeout=SUBPROCESS_HANG_GUARD_SECONDS,
            )
        except subprocess.TimeoutExpired as exc:
            stdout = exc.stdout or ""
            stderr = exc.stderr or ""
            self.fail(f"driver timed out\nstdout={stdout}\nstderr={stderr}")

    def invoke_with_controlled_tools(self, extra_env=None, dest_name="app"):
        """Run the driver with synchronous tool results, not load-sensitive child processes."""
        self.dest = self.root / dest_name
        self.save(self.base)

        spec = spec_from_file_location("new_project_under_test", DRIVER)
        self.assertIsNotNone(spec)
        driver = module_from_spec(spec)
        self.assertIsNotNone(spec.loader)
        spec.loader.exec_module(driver)

        tools = ControlledTools(self.log)
        stdout = StringIO()
        stderr = StringIO()
        with patch.dict(os.environ, self.command_env(extra_env), clear=True):
            with patch.object(driver.subprocess, "run", tools):
                with redirect_stdout(stdout), redirect_stderr(stderr):
                    try:
                        driver.main([str(self.dest), "--var-file", str(self.answers)])
                        returncode = 0
                    except SystemExit as exc:
                        returncode = exc.code if isinstance(exc.code, int) else 1
        return subprocess.CompletedProcess([], returncode, stdout.getvalue(), stderr.getvalue())

    def assert_line(self, completed, code, cause, recovery):
        self.assertNotEqual(completed.returncode, 0, completed.stderr)
        lines = [line for line in completed.stderr.splitlines() if line]
        self.assertEqual(lines, [f"{code} {cause} {DASH} {recovery}"])
        self.assertNotIn("\n", completed.stderr.rstrip("\n") + "x")

    def assert_absent_cargo(self, completed):
        text = self.log.read_text(encoding="utf-8") if self.log.exists() else ""
        self.assertNotIn("generate", text, completed.stderr)
        self.assertFalse(self.dest.exists())

    def test_schema_invalid_does_not_call_cargo(self):
        self.install_success_stubs()
        for name in ("missing-key.json", "wrong-type.json", "db-outside-enum.json", "unknown-key.json"):
            with self.subTest(name=name):
                if self.log.exists():
                    self.log.unlink()
                if self.dest.exists():
                    self.dest.rmdir()
                answers = json.loads((ROOT / "tests" / "fixtures" / "refused" / name).read_text())
                completed = self.invoke(answers=answers)
                self.assert_line(completed, "GEN.SCHEMA_INVALID", *INVENTORY["GEN.SCHEMA_INVALID"])
                self.assert_absent_cargo(completed)

    def test_both_is_schema_invalid_before_cargo(self):
        self.install_success_stubs()
        answers = json.loads((ROOT / "tests" / "fixtures" / "refused" / "both.json").read_text())
        completed = self.invoke(answers=answers)
        self.assert_line(completed, "GEN.SCHEMA_INVALID", *INVENTORY["GEN.SCHEMA_INVALID"])
        self.assert_absent_cargo(completed)

    def test_invalid_names_come_from_the_vector_file(self):
        self.install_success_stubs()
        vectors = json.loads((ROOT / "tests" / "fixtures" / "app-name-vectors.json").read_text())
        self.assertEqual(vectors["code"], "APP.INVALID_NAME")
        for name in vectors["reject"]:
            with self.subTest(name=name):
                if self.log.exists():
                    self.log.unlink()
                answers = dict(self.base)
                answers["project_name"] = name
                completed = self.invoke(answers=answers)
                self.assert_line(completed, "APP.INVALID_NAME", *INVENTORY["APP.INVALID_NAME"])
                self.assert_absent_cargo(completed)

    def test_tool_missing_names_sc_compose(self):
        self.stub(
            "cargo",
            f'#!/bin/sh\necho "cargo $*" >> "{self.log}"\n'
            'if [ "$1" = "generate" ] && [ "$2" = "--version" ]; then echo "cargo-generate 0.25.1"; exit 0; fi\n'
            "exit 0\n",
        )
        self.stub("just", "#!/bin/sh\nexit 0\n")
        completed = self.invoke(path=str(self.bin))
        self.assert_line(completed, "GEN.TOOL_MISSING", *INVENTORY["GEN.TOOL_MISSING"])
        stderr = completed.stderr
        self.assertIn("sc-compose", stderr)
        self.assertIn("SC_COMPOSE", stderr)
        self.assertIn("PATH", stderr)
        self.assert_absent_cargo(completed)

    def test_destination_conflict(self):
        self.install_success_stubs()
        self.dest.mkdir()
        completed = self.invoke()
        self.assert_line(completed, "GEN.DEST_CONFLICT", *INVENTORY["GEN.DEST_CONFLICT"])
        text = self.log.read_text(encoding="utf-8") if self.log.exists() else ""
        self.assertNotIn("generate", text)

    def test_prefers_sc_compose_env_and_ignores_wyvern(self):
        self.install_success_stubs()
        preferred = self.root / "preferred"
        write_script(
            self.root,
            "preferred",
            f"""#!/bin/sh
echo "preferred $*" >> "{self.log}"
prev=""
for arg in "$@"; do
  if [ "$prev" = "--output" ]; then
    printf 'rendered\\n' > "$arg"
  fi
  prev="$arg"
done
exit 0
""",
        )
        self.stub("sc-compose", f'#!/bin/sh\necho "path-compose $*" >> "{self.log}"\nexit 1\n')
        completed = self.invoke_with_controlled_tools(extra_env={"SC_COMPOSE": str(preferred)})
        self.assertEqual(completed.returncode, 0, completed.stderr)
        text = self.log.read_text(encoding="utf-8")
        self.assertIn("preferred", text)
        self.assertNotIn("path-compose", text)
        self.assertNotIn("wyvern", text)
        self.assertIn("--init", text)
        self.assertIn("--silent", text)
        self.assertIn("--template-values-file", text)
        self.assertIn("--force", text)
        self.assertIn("--no-workspace", text)

    def test_release_mode_skips_the_patch(self):
        self.install_success_stubs()
        completed = self.invoke_with_controlled_tools(extra_env={"SC_RUNTIME_RELEASE": "1"})
        self.assertEqual(completed.returncode, 0, completed.stderr)
        text = (self.dest / "Cargo.toml").read_text(encoding="utf-8")
        self.assertNotIn("[patch.crates-io]", text)

    def test_dev_mode_writes_the_checkout_patch(self):
        self.install_success_stubs()
        completed = self.invoke_with_controlled_tools()
        self.assertEqual(completed.returncode, 0, completed.stderr)
        text = (self.dest / "Cargo.toml").read_text(encoding="utf-8")
        self.assertIn("[patch.crates-io]", text)
        for name in ("sc-config", "sc-transport", "sc-command", "sc-runtime"):
            self.assertIn(str((ROOT / "crates" / name).resolve().as_posix()), text)

    def test_values_failure_stops_before_cargo(self):
        self.install_success_stubs()
        blocked = self.root / "not-a-directory"
        blocked.write_text("file", encoding="utf-8")
        completed = self.invoke(extra_env={"SC_RUNTIME_VALUES_DIR": str(blocked)})
        self.assert_line(
            completed,
            "GEN.STEP_FAILED",
            "step is values",
            "fix it or remove the partial destination; later steps do not run",
        )
        self.assert_absent_cargo(completed)

    def test_each_pipeline_step_failure_stops(self):
        cases = [
            ("cargo-generate", "cargo", 1, []),
            ("sc-compose", "sc-compose", 1, ["cargo-generate"]),
            ("setup", "just", 1, ["cargo-generate", "sc-compose"]),
            ("lint", "just", 1, ["setup"]),
            ("test", "just", 1, ["setup", "lint"]),
            ("build-cli", "just", 1, ["setup", "lint", "test"]),
            ("build-daemon", "just", 1, ["setup", "lint", "test", "build-cli"]),
        ]
        for step, tool, _code, earlier in cases:
            with self.subTest(step=step):
                if self.log.exists():
                    self.log.unlink()
                self.install_failing(step)
                completed = self.invoke(dest_name=step)
                self.assert_line(
                    completed,
                    "GEN.STEP_FAILED",
                    f"step is {step}",
                    "fix it or remove the partial destination; later steps do not run",
                )
                text = self.log.read_text(encoding="utf-8") if self.log.exists() else ""
                for name in earlier:
                    if name == "cargo-generate":
                        self.assertIn("generate", text)
                    elif name == "sc-compose":
                        self.assertIn("sc-compose", text)
                    else:
                        self.assertIn(f"just {name}", text)
                later = {
                    "cargo-generate": ["sc-compose", "setup"],
                    "sc-compose": ["setup", "lint"],
                    "setup": ["lint"],
                    "lint": ["test"],
                    "test": ["build-cli"],
                    "build-cli": ["build-daemon"],
                    "build-daemon": [],
                }[step]
                for name in later:
                    self.assertNotIn(f"just {name}", text)
                if step == "cargo-generate":
                    self.assertNotIn("sc-compose", text)
                if tool == "just":
                    self.assertIn(f"step-output {step}", completed.stdout)
                self.assertNotIn("Traceback", completed.stderr)
                self.assertNotIn("Traceback", completed.stdout)

    def install_failing(self, step: str):
        log = self.log
        cargo_status = 1 if step == "cargo-generate" else 0
        compose_status = 1 if step == "sc-compose" else 0
        self.stub(
            "cargo",
            f"""#!/bin/sh
echo "cargo $*" >> "{log}"
if [ "$1" = "generate" ] && [ "$2" = "--version" ]; then
  echo "cargo-generate 0.25.1"
  exit 0
fi
dest=""
prev=""
for arg in "$@"; do
  if [ "$prev" = "--destination" ]; then dest="$arg"; fi
  prev="$arg"
done
if [ -n "$dest" ]; then
  mkdir -p "$dest"
  printf 'name = "app"\\n' > "$dest/Cargo.toml"
  printf 'j2\\n' > "$dest/AGENTS.md.j2"
  printf 'j2\\n' > "$dest/CLAUDE.md.j2"
fi
echo "step-output cargo"
exit {cargo_status}
""",
        )
        self.stub(
            "sc-compose",
            f"""#!/bin/sh
echo "sc-compose $*" >> "{log}"
prev=""
for arg in "$@"; do
  if [ "$prev" = "--output" ]; then printf 'rendered\\n' > "$arg"; fi
  prev="$arg"
done
exit {compose_status}
""",
        )
        fail_recipe = step if step in {"setup", "lint", "test", "build-cli", "build-daemon"} else ""
        self.stub(
            "just",
            f"""#!/bin/sh
echo "just $1" >> "{log}"
echo "step-output $1"
if [ "$1" = "{fail_recipe}" ]; then
  exit 1
fi
exit 0
""",
        )


    def test_missing_cargo_has_no_traceback(self):
        self.install_success_stubs()
        (self.bin / "cargo").unlink()
        completed = self.invoke()
        self.assert_line(
            completed,
            "GEN.TOOL_MISSING",
            "cargo is not on PATH",
            "install cargo on PATH; later steps do not run",
        )
        self.assertNotIn("Traceback", completed.stderr)
        self.assertNotIn("Traceback", completed.stdout)
        self.assertFalse(self.dest.exists())

    def test_wrong_cargo_generate_version_is_one_line(self):
        self.install_success_stubs()
        self.stub(
            "cargo",
            "#!/bin/sh\n"
            'if [ "$1" = "generate" ] && [ "$2" = "--version" ]; then\n'
            '  echo "cargo-generate 0.0.0"\n'
            "  exit 0\n"
            "fi\n"
            "exit 0\n",
        )
        completed = self.invoke()
        self.assert_line(
            completed,
            "GEN.TOOL_MISSING",
            "cargo-generate is not 0.25.1",
            "install cargo-generate 0.25.1; cargo generate does not run",
        )
        self.assertNotIn("Traceback", completed.stderr)
        self.assertFalse(self.dest.exists())

    def test_sc_compose_override_missing_file(self):
        self.install_success_stubs()
        completed = self.invoke(extra_env={"SC_COMPOSE": str(self.root / "missing-compose")})
        self.assert_line(
            completed,
            "GEN.TOOL_MISSING",
            "SC_COMPOSE does not point at an executable file",
            "set SC_COMPOSE to the sc-compose binary; cargo generate does not run",
        )
        self.assertNotIn("Traceback", completed.stderr)
        self.assertFalse(self.dest.exists())


if __name__ == "__main__":
    unittest.main()
