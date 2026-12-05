"""Normal dependency graph proof, kept separate from dev test feature unification."""

import json
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "generation"))
from owned_process import run

manifest = pathlib.Path(__file__).with_name("Cargo.toml")
for features in ([], ["--features", "monty"]):
    result = run(
        [
            "cargo",
            "tree",
            "--manifest-path",
            str(manifest),
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p}",
            "--offline",
            *features,
        ],
        timeout=120,
        capture_output=True,
        text=True,
        check=True,
    )
    names = {line.split()[0] for line in result.stdout.splitlines() if line.strip()}
    forbidden = {
        "axum",
        "rmcp",
        "clap",
        "sc-observability",
        "sc-command-server",
        "sc-runtime",
        "atm",
        "jev",
    }
    assert not names & forbidden, names & forbidden
    assert ("monty" in names) == bool(features)
    metadata = json.loads(
        run(
            [
                "cargo",
                "metadata",
                "--manifest-path",
                str(manifest),
                "--no-deps",
                "--format-version",
                "1",
                "--offline",
            ],
            timeout=120,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
    )
    consumer = metadata["packages"][0]
    sdk_edges = [
        edge["name"]
        for edge in consumer["dependencies"]
        if edge.get("kind") is None and edge["name"].startswith("sc-")
    ]
    assert set(sdk_edges) == {"sc-cron", "sc-storage", "sc-runtime-db-sqlite"}, (
        sdk_edges
    )
print("PASS default and Monty normal graphs; consumer owns its storage adapter")
