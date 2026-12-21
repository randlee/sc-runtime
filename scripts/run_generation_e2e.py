"""Exercise the generated UI projects through the real driver and Playwright."""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from tests.integration.generation.liquid import unrendered_files
from tests.integration.generation.owned_process import FAILURE_GUARD, run

SMOKE_FIXTURES = {"sqlite-ui-web.json", "sqlite-ui-desktop-mcp-app.json"}


def browser_report(path: Path, fixture: str) -> str:
    """Report actual Playwright outcomes; skipped cases are not verified."""
    stats = json.loads(path.read_text(encoding="utf-8"))["stats"]
    passed, skipped = stats["expected"], stats["skipped"]
    if (
        type(passed) is not int
        or type(skipped) is not int
        or passed < 0
        or skipped < 0
        or not passed + skipped
    ):
        raise ValueError(f"{fixture}: invalid or empty Playwright results")
    return f"{fixture}: {passed} passed, {skipped} skipped; skipped tests were not verified"


def main() -> None:
    node = shutil.which("node")
    if node is None:
        raise RuntimeError("Node 22 is required for the generated UI smoke tests")
    env = dict(os.environ, SC_UI_NODE=node, SC_RUNTIME_RELEASE="0")
    with tempfile.TemporaryDirectory(prefix="sc-runtime-generation-e2e-") as temporary:
        base = Path(temporary)
        target = Path(env.get("SC_RUNTIME_GENERATED_TARGET_DIR", base / "target"))
        env["CARGO_TARGET_DIR"] = str(target.resolve())
        installed_browser = False
        for fixture in sorted((ROOT / "wizard/fixtures").glob("*.json")):
            answers = json.loads(fixture.read_text())
            if answers.get("ui", "none") == "none":
                continue
            project = base / fixture.stem

            def command(args, cwd=project, label=fixture.name, environment=None):
                print(f"{label}: {' '.join(map(str, args))}", flush=True)
                run(
                    list(map(str, args)),
                    cwd=cwd,
                    env=env if environment is None else environment,
                    timeout=FAILURE_GUARD,
                    stdin=subprocess.DEVNULL,
                    check=True,
                )

            command(
                ["just", "new", project, "--var-file", fixture],
                cwd=ROOT,
            )
            if failures := unrendered_files(project):
                raise AssertionError(f"{fixture.name}: unrendered Liquid: {failures}")
            command(
                [
                    "npm",
                    "--prefix",
                    "ui",
                    "exec",
                    "playwright",
                    "--",
                    "test",
                    "--config",
                    "ui/playwright.config.ts",
                    "--list",
                ]
            )
            if fixture.name in SMOKE_FIXTURES:
                if not installed_browser:
                    command(
                        [
                            "npm",
                            "--prefix",
                            "ui",
                            "exec",
                            "playwright",
                            "--",
                            "install",
                            "chromium",
                        ]
                    )
                    installed_browser = True
                command(["cargo", "build", "-p", f"{answers['project_name']}-daemon"])
                report = project / "playwright-results.json"
                command(
                    [
                        "npm",
                        "--prefix",
                        "ui",
                        "run",
                        "test:e2e",
                        "--",
                        "--reporter=json",
                    ],
                    environment=dict(env, PLAYWRIGHT_JSON_OUTPUT_NAME=str(report)),
                )
                print(browser_report(report, fixture.name), flush=True)
                command(
                    [
                        "cargo",
                        "test",
                        "-p",
                        f"{answers['project_name']}-daemon",
                        "--test",
                        "parity",
                        "node_rejects_a_file_without_execute_permission",
                    ]
                )
        print(
            "Generated UI discovery and browser smoke commands completed; see skip counts above",
            flush=True,
        )


if __name__ == "__main__":
    main()
