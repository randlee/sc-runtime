#!/usr/bin/env python3
"""Fail when a crate exceeds its frozen production-line budget."""

import json
import sys
import tomllib

totals = {
    crate["crate"]: crate["prod"]
    for crate in json.load(sys.stdin)["data"]["crate_totals"]
}
with open(sys.argv[1], "rb") as plan_file:
    plan = tomllib.load(plan_file)
limits = {
    item["crate"]: item["target"] for item in plan["reduce"]
} | {
    "sc-runtime-db-sqlite": plan["budget"]["sc-runtime-db-sqlite"]["target"]
}
over = [
    f"{crate}: {totals.get(crate, 0)} > {target}"
    for crate, target in limits.items()
    if totals.get(crate, 0) > target
]
print("\n".join(over) or "crate budgets: ok")
sys.exit(1 if over else 0)
