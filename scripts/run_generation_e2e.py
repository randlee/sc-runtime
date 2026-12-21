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

            def command(args, cwd=project, label=fixture.name):
                print(f"{label}: {' '.join(map(str, args))}", flush=True)
                run(
                    list(map(str, args)),
                    cwd=cwd,
                    env=env,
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
                command(["npm", "--prefix", "ui", "run", "test:e2e"])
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
            "Generated UI discovery and both browser smoke commands passed", flush=True
        )


if __name__ == "__main__":
    main()
