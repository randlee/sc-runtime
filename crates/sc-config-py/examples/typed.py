"""Both public functions and both dictionary branches, checked in strict mode."""

from collections.abc import Sequence

import sc_config

# PyO3 map inputs are dicts; annotate their covariant inner sequences.
aliases: dict[str, Sequence[str]] = {"TOOL_X": ("x",)}
accepts: dict[str, Sequence[Sequence[str]]] = {"tool": (("x",),)}

standard = sc_config.load_standard(
    "sc",
    ["tool"],
    project_root=".",
    home=".",
    system_dir=".",
    environment={},
    env_prefixes=["TOOL_"],
    aliases=aliases,
    accepts=accepts,
    defaults={"x": 1},
    flags={"x": 2},
)
if standard["ok"] is True:
    print(standard["value"])
    for path, kind, name in standard["provenance"]:
        print(path, kind, name)
else:
    print(
        standard["error"]["code"],
        standard["error"]["message"],
        standard["error"]["recovery"],
    )

files = sc_config.load_files(
    [("missing.json", False)], environment={}, env_prefixes=[], defaults={}
)
if files["ok"] is True:
    print(files["value"], files["provenance"])
else:
    print(files["error"]["code"], files["error"]["message"], files["error"]["recovery"])
