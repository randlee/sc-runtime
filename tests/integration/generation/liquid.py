"""Recognize intentional downstream syntax while rejecting leftover Liquid."""

import os
import re
from pathlib import Path


def remaining_liquid(path: Path, relative: str) -> list[str]:
    try:
        text = path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        return []
    if relative in ("AGENTS.md.j2", "CLAUDE.md.j2"):
        text = re.sub(r"\{\{\s*(?:project_name|db|mcp|licence)\s*\}\}", "", text)
    elif relative == "ui/src/WidgetForm.vue":
        text = re.sub(r"\{\{\s*(?:widget\.id|widget\.name|error|hint)\s*\}\}", "", text)
    elif relative == "Justfile":
        text = re.sub(r"\{\{(?:python|profile|layer|mode)\}\}", "", text)
    elif relative.startswith(".github/workflows/"):
        text = re.sub(r"\$\{\{[^{}]*\}\}", "", text)
    return [delimiter for delimiter in ("{{", "{%", "{#") if delimiter in text]


def unrendered_files(root: Path) -> list[tuple[str, list[str]]]:
    failures = []
    for directory, dirs, files in os.walk(root):
        relative_dir = Path(directory).relative_to(root)
        # Installed tools/dependencies and build outputs are not template sources.
        dirs[:] = [
            name
            for name in dirs
            if name not in (".git", "node_modules", "target", "venv", "__pycache__")
            and (relative_dir / name).as_posix() not in ("ui/dist", "tools/bin")
        ]
        for name in files:
            path = Path(directory) / name
            relative = path.relative_to(root).as_posix()
            if delimiters := remaining_liquid(path, relative):
                failures.append((relative, delimiters))
    return sorted(failures)
