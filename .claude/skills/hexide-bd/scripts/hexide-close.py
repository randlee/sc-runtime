#!/usr/bin/env python3
"""hexide-lite close hook: a dev closes its own module bead with this, never by hand.

Checks, at the shared wave worktree's HEAD:
  1. the bead is in progress and assigned to $ATM_IDENTITY;
  2. for --outcome fixed or partial: the commit is pushed (origin/<branch> contains it), its subject starts with
     "<bead>: " and it carries a "Bead: <bead>" trailer, and every path in it is inside metadata.paths;
  3. for --outcome not_reproducible: no commit is needed; --evidence must name the test or file:line checked.
Then it closes the bead with the commit id and closes the ATM task with the report, both in one run.
Prints one JSON line: {"ok": true, ...} or {"ok": false, "error": "<CODE>", "fix": "..."}. Exit 0 or 1.
"""

import argparse
import json
import os
import subprocess
import sys


def run(*cmd, cwd=None):
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    if p.returncode != 0:
        fail(
            "COMMAND.FAILED", f"{' '.join(cmd)}: {p.stderr.strip() or p.stdout.strip()}"
        )
    return p.stdout.strip()


def fail(code, fix):
    print(json.dumps({"ok": False, "error": code, "fix": fix}))
    sys.exit(1)


def inside(path, prefixes):
    return any(
        path == p.rstrip("/") or path.startswith(p.rstrip("/") + "/") for p in prefixes
    )


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bead", required=True)
    ap.add_argument(
        "--outcome", required=True, choices=["fixed", "partial", "not_reproducible"]
    )
    ap.add_argument(
        "--commit",
        help="the bead's commit (default HEAD); required unless not_reproducible",
    )
    ap.add_argument(
        "--evidence",
        required=True,
        help="commands run and their results, or the reproduction attempt",
    )
    ap.add_argument(
        "--not-done", default="", help="for partial: which tasks are not done and why"
    )
    a = ap.parse_args()

    me = os.environ.get("ATM_IDENTITY") or fail(
        "IDENTITY.MISSING", "run as the assigned roster member"
    )
    bead = json.loads(run("bd", "show", a.bead, "--json"))[0]
    # The crate's feature (the bead's parent) holds module, paths and commands; the wave bead holds worktree.
    feature = (
        json.loads(run("bd", "show", bead["parent"], "--json"))[0]
        if bead.get("parent")
        else {}
    )
    meta = {**(feature.get("metadata") or {}), **(bead.get("metadata") or {})}
    wt, paths = meta.get("worktree"), meta.get("paths")
    if not wt or not paths:
        fail(
            "BEAD.BRIEF",
            "no worktree (wave bead) or paths (crate feature) in metadata; ask the lead",
        )
    if bead.get("status") != "in_progress" or bead.get("assignee") != me:
        fail(
            "BEAD.NOT_YOURS",
            f"bead is {bead.get('status')} / {bead.get('assignee')}; claim it first",
        )
    if a.outcome == "partial" and not a.not_done:
        fail("REPORT.PARTIAL", "--not-done must list the unfinished tasks")

    sha = "none"
    if a.outcome != "not_reproducible":
        sha = run("git", "rev-parse", a.commit or "HEAD", cwd=wt)
        branch = run("git", "rev-parse", "--abbrev-ref", "HEAD", cwd=wt)
        run("git", "fetch", "-q", "origin", branch, cwd=wt)
        if subprocess.run(
            ["git", "merge-base", "--is-ancestor", sha, f"origin/{branch}"], cwd=wt
        ).returncode:
            fail("COMMIT.NOT_PUSHED", f"push {sha[:8]} to origin/{branch}, then rerun")
        msg = run("git", "log", "-1", "--format=%B", sha, cwd=wt)
        if not msg.startswith(f"{a.bead}: ") or f"Bead: {a.bead}" not in msg:
            fail(
                "COMMIT.MESSAGE",
                f"first line '{a.bead}: <title>' and trailer 'Bead: {a.bead}' are required",
            )
        files = run("git", "show", "--format=", "--name-only", sha, cwd=wt).splitlines()
        outside = [f for f in files if f and not inside(f, paths)]
        if outside:
            fail(
                "COMMIT.OUTSIDE_MODULE",
                f"commit touches {outside}; commit only {paths} (git commit --only)",
            )

    report = (
        f"# {a.bead} {a.outcome}\n\nModule: {meta.get('module')}\nCommit: {sha}\n\n"
        f"## Evidence\n{a.evidence}\n"
        + (f"\n## Not done\n{a.not_done}\n" if a.not_done else "")
    )
    reason = f"{a.outcome} at {sha}"
    if a.outcome == "partial":
        run("bd", "update", a.bead, "--append-notes", report)
    else:
        run("bd", "close", a.bead, "--reason", reason)
    run("atm", "task", "close", a.bead, "completed", reason, report)
    print(
        json.dumps(
            {
                "ok": True,
                "bead": a.bead,
                "outcome": a.outcome,
                "commit": sha,
                "bead_closed": a.outcome != "partial",
            }
        )
    )


if __name__ == "__main__":
    main()
