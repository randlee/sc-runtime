#!/usr/bin/env python3
"""Report budget overages and fail for missing or unreadable budget inputs."""

import json
from pathlib import Path
import sys
import tomllib


def npm_lines(root):
    count = 0
    for path in root.rglob("*.ts"):
        if "generated" in path.relative_to(root).parts:
            continue
        block = False
        quote = None
        escaped = False
        for line in path.read_text(encoding="utf-8").splitlines():
            code = False
            i = 0
            while i < len(line):
                pair = line[i : i + 2]
                char = line[i]
                if block:
                    if pair == "*/":
                        block = False
                        i += 2
                        continue
                elif quote:
                    if not char.isspace():
                        code = True
                    if escaped:
                        escaped = False
                    elif char == "\\":
                        escaped = True
                    elif char == quote:
                        quote = None
                elif pair == "//":
                    break
                elif pair == "/*":
                    block = True
                    i += 2
                    continue
                elif char in "\"'`":
                    quote = char
                    code = True
                elif not char.isspace():
                    code = True
                i += 1
            count += code
    return count


usage = (
    "Usage: sc-lint lint line-counts --root . --config sc-lint.toml --json | "
    "python3 scripts/check_crate_budgets.py docs/plans/phase-j/plan.toml"
)
if len(sys.argv) != 2 or sys.stdin.isatty():
    sys.exit(usage)
try:
    report = json.load(sys.stdin)
except json.JSONDecodeError as error:
    reason = "invalid JSON" if error.doc.strip() else "empty input"
    sys.exit(f"crate budgets: {reason} from stdin.\n{usage}")

totals = {crate["crate"]: crate["prod"] for crate in report["data"]["crate_totals"]}
with open(sys.argv[1], "rb") as plan_file:
    plan = tomllib.load(plan_file)
with open("Cargo.toml", "rb") as workspace_file:
    workspace = tomllib.load(workspace_file)["workspace"]
workspace_crates = set()
for pattern in workspace["members"]:
    paths = list(Path(".").glob(pattern))
    if not paths:
        raise ValueError(f"workspace member has no match: {pattern}")
    for path in paths:
        with (path / "Cargo.toml").open("rb") as manifest:
            workspace_crates.add(tomllib.load(manifest)["package"]["name"])
entries = plan.get("reduce", [])
limits = {item["crate"]: item["target"] for item in entries}
errors = []
overages = []
for entry in entries:
    if entry.get("kind") == "npm":
        name = entry["crate"]
        if name in workspace_crates or name in totals:
            errors.append(f"{name}: npm entry conflicts with workspace crate")
        else:
            totals[name] = npm_lines(Path(entry["path"]))
for name in sorted(workspace_crates - limits.keys()):
    errors.append(f"{name}: missing budget")
for entry in entries:
    name, target = entry["crate"], entry["target"]
    if entry.get("kind") != "npm" and name not in workspace_crates:
        errors.append(f"{name}: missing from workspace")
    elif name not in totals:
        errors.append(f"{name}: missing from line-count results")
    elif totals[name] > target:
        overages.append(f"OVER {name} {totals[name]}/{target}")
print("\n".join(errors + overages) or "crate budgets: ok")
sys.exit(1 if errors else 0)
