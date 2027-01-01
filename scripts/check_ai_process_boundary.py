#!/usr/bin/env python3
"""Enforce REQ-AI-0017: sc-ai delegates process execution to sc-invoke."""

from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1] / "crates/sc-ai/src"
FORBIDDEN = re.compile(
    r"\b(?:tokio\s*::\s*process|std\s*::\s*process|Command\s*::\s*new)\b"
)


def violations(root: Path):
    found = []
    for path in root.rglob("*.rs"):
        source = path.read_text()
        for match in FORBIDDEN.finditer(source):
            number = source.count("\n", 0, match.start()) + 1
            found.append((path, number, match.group()))
    return found


def main():
    if not ROOT.is_dir():
        print(f"missing sc-ai source directory: {ROOT}", file=sys.stderr)
        return 1
    found = violations(ROOT)
    for path, number, line in found:
        print(f"{path}:{number}: forbidden process symbol: {line}", file=sys.stderr)
    if found:
        return 1
    print("sc-ai process boundary: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
