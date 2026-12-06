#!/usr/bin/env python3
"""Verify committed benchmark evidence without running a controlled-host campaign.

Measurements are produced and reviewed separately. This check verifies their
recorded provenance and release equivalence, not the honesty of their author;
independent quality-manager review remains required.
"""

from __future__ import annotations

import argparse
import ast
import tomllib
import importlib.util
import importlib.machinery
import html
import json
import math
import re
import subprocess
import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CASES = frozenset({"cli", "py_render", "py_hook", "monty", "production_bridge"})


class EvidenceError(Exception):
    """Committed evidence does not establish release readiness."""


# Toolchain every authoritative campaign must be measured with.
RUSTC_VERSION = "1.98.1"


def git(root: Path, *args: str) -> str:
    try:
        return subprocess.run(
            ["git", *args],
            cwd=root,
            check=True,
            text=True,
            capture_output=True,
            timeout=30,
        ).stdout
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
        raise EvidenceError(f"git evidence check failed: {' '.join(args)}") from exc


def report_change(line: str, directories: set[str]) -> bool:
    status, _, path = line.partition("\t")
    parent, _, name = path.rpartition("/")
    if parent not in directories:
        return False
    if name == "index.html":
        return status in {"A", "M"}
    return status == "A" and bool(
        re.fullmatch(
            r"\d{8}T\d{6}(?:\d{6})?Z(?:-[A-Za-z0-9._-]+)?\.(?:campaign\.json|attempt\.json|samples\.jsonl|html)",
            name,
        )
    )


def positive_number(value: object) -> bool:
    return (
        not isinstance(value, bool)
        and isinstance(value, (int, float))
        and math.isfinite(value)
        and value > 0
    )


def is_ancestor(root: Path, ancestor: str, descendant: str) -> bool:
    result = subprocess.run(
        ["git", "merge-base", "--is-ancestor", ancestor, descendant],
        cwd=root,
        check=False,
        capture_output=True,
        text=True,
        timeout=30,
    )
    if result.returncode not in (0, 1):
        raise EvidenceError(f"cannot check ancestry: {result.stderr.strip()}")
    return result.returncode == 0


def workspace_closure(root: Path, subsystem: str) -> set[str] | None:
    """Resolve all local dependency kinds conservatively from workspace manifests."""
    manifests = list((root / "crates").glob("*/Cargo.toml"))
    packages = {}
    try:
        workspace = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
        workspace_deps = workspace.get("workspace", {}).get("dependencies", {})
        for path in manifests:
            data = tomllib.loads(path.read_text(encoding="utf-8"))
            packages[data["package"]["name"]] = (
                path.parent.relative_to(root).as_posix(),
                data,
            )
        roots = (
            {"sc-cron"}
            if subsystem == "monty"
            else {"sc-storage", "sc-runtime-db-sqlite"}
        )
        if not roots <= packages.keys():
            return None
        pending, seen = list(roots), set()
        while pending:
            name = pending.pop()
            if name in seen:
                continue
            seen.add(name)
            data = packages[name][1]
            sections = [data, *data.get("target", {}).values()]
            for section in sections:
                for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
                    for alias, spec in section.get(kind, {}).items():
                        inherited = (
                            workspace_deps.get(alias, {})
                            if isinstance(spec, dict) and spec.get("workspace")
                            else {}
                        )
                        dependency = (
                            spec.get("package", alias)
                            if isinstance(spec, dict)
                            else alias
                        )
                        if dependency == alias and isinstance(inherited, dict):
                            dependency = inherited.get("package", alias)
                        if dependency in packages:
                            pending.append(dependency)
        return {packages[name][0] for name in seen}
    except (OSError, KeyError, TypeError, tomllib.TOMLDecodeError):
        return None


def material_input(
    path: str, subsystem: str | None = None, closure: set[str] | None = None
) -> bool:
    """Inputs that can change the benchmark binary, workload or interpretation."""
    name = Path(path).name
    if name in {
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain",
        "rust-toolchain.toml",
    } or path.startswith(".cargo/"):
        return True
    if subsystem and path.startswith("scripts/benchmark/"):
        other = "sqlite" if subsystem == "monty" else "monty"
        if path.startswith(f"scripts/benchmark/{other}/"):
            return False
    if path.startswith("crates/") and closure is not None:
        return any(
            path.startswith(directory + "/") for directory in closure
        ) and not path.endswith((".md", ".rst"))
    if path.endswith((".rs", ".c", ".h", ".cc", ".cpp")):
        return True
    if path.startswith("crates/") and not path.endswith((".md", ".rst")):
        return True
    if (
        path.startswith("scripts/benchmark/")
        and path
        not in {
            "scripts/benchmark/check_release_evidence.py",
            "scripts/benchmark/evidence.py",
        }
        and not path.endswith(".md")
    ):
        return True
    return False


def _workspace_version(root: Path, revision: str) -> str:
    try:
        value = tomllib.loads(git(root, "show", f"{revision}:Cargo.toml"))["workspace"][
            "package"
        ]["version"]
    except (KeyError, tomllib.TOMLDecodeError, EvidenceError) as exc:
        raise EvidenceError("cannot read workspace version") from exc
    if not isinstance(value, str) or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", value):
        raise EvidenceError("invalid workspace version")
    return value


def version_only_change(root: Path, base: str, path: str) -> bool:
    """Ignore only lockstep workspace patch versions, retaining dependency content."""
    if Path(path).name not in {"Cargo.toml", "Cargo.lock", "pyproject.toml"}:
        return False
    try:
        old_version = _workspace_version(root, base)
        new_version = _workspace_version(root, "HEAD")
        old_parts, new_parts = old_version.split("."), new_version.split(".")
        if old_parts[:2] != new_parts[:2] or int(new_parts[2]) <= int(old_parts[2]):
            return False
        old = tomllib.loads(git(root, "show", f"{base}:{path}"))
        new = tomllib.loads(git(root, "show", f"HEAD:{path}"))

        def normalize(value, version):
            if isinstance(value, dict):
                for key, item in value.items():
                    if (
                        key == "version"
                        and isinstance(item, str)
                        and item.lstrip("=") == version
                    ):
                        if "path" in value or (
                            "source" not in value and "name" in value
                        ):
                            value[key] = (
                                "=" * item.startswith("=") + "<workspace-version>"
                            )
                    else:
                        normalize(item, version)
            elif isinstance(value, list):
                for item in value:
                    normalize(item, version)

        # Root workspace and Python project versions have no enclosing name/path.
        for doc, version in ((old, old_version), (new, new_version)):
            if path == "Cargo.toml":
                doc["workspace"]["package"]["version"] = "<workspace-version>"
            if (
                path.endswith("pyproject.toml")
                and doc.get("project", {}).get("version") == version
            ):
                doc["project"]["version"] = "<workspace-version>"
            if Path(path).name == "Cargo.lock":
                local_names = {
                    entry.get("name")
                    for entry in doc.get("package", [])
                    if "source" not in entry and entry.get("version") == version
                }
                for entry in doc.get("package", []):
                    dependencies = entry.get("dependencies", [])
                    for index, dependency in enumerate(dependencies):
                        for name in local_names:
                            if name and dependency == f"{name} {version}":
                                dependencies[index] = f"{name} <workspace-version>"
            normalize(doc, version)
        return old == new
    except (KeyError, TypeError, tomllib.TOMLDecodeError, EvidenceError):
        return False


NON_MATERIAL_BENCHMARK = {
    # These removed legacy dispatchers never contributed to the measurement.
    "scripts/benchmark/justfile",
    "scripts/benchmark/monty_compose_campaign.py",
    "scripts/benchmark/benchmark.py",
    "scripts/benchmark/render_report.py",
    "scripts/benchmark/sqlite/render.py",
    "scripts/benchmark/check_release_evidence.py",
    "scripts/benchmark/evidence.py",
}


def monty_presentation_only(root: Path, base: str, path: str) -> bool:
    if path != "scripts/benchmark/monty/campaign.py":
        return False
    ignored = {
        "render_index",
        "write_index",
        "index_only",
        "check_index",
        "publish",
        "show",
        "latest_report",
        "open_report",
        "campaign_examples_html",
        "floor_table",
    }

    def normalized(revision):
        tree = ast.parse(git(root, "show", f"{revision}:{path}"))
        tree.body = [
            node
            for node in tree.body
            if not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef))
            or node.name not in ignored
        ]
        return ast.dump(tree, include_attributes=False)

    try:
        return normalized(base) == normalized("HEAD")
    except (EvidenceError, SyntaxError):
        return False


def source_equivalent(
    root: Path,
    sha: object,
    directories: set[str],
    tag_commit: str,
    subsystem: str | None = None,
) -> bool:
    if not isinstance(sha, str) or not re.fullmatch(r"[0-9a-f]{40}", sha):
        raise EvidenceError("invalid measured source SHA")
    resolved = git(root, "rev-parse", "--verify", f"{sha}^{{commit}}").strip()
    if (
        resolved != sha
        or not is_ancestor(root, tag_commit, sha)
        or not is_ancestor(root, sha, "HEAD")
    ):
        return False
    # Compare actual input trees: publishing workflows and documentation do not
    # alter a benchmark, but source, build inputs, harnesses and baselines do.
    closure = workspace_closure(root, subsystem) if subsystem else None
    for base in (tag_commit, sha):
        changes = git(
            root, "diff", "--name-status", "--no-renames", base, "HEAD"
        ).splitlines()
        for line in changes:
            _, _, path = line.partition("\t")
            if (
                material_input(path, subsystem, closure)
                and path not in NON_MATERIAL_BENCHMARK
            ):
                status = line.partition("\t")[0]
                if status != "M" or not (
                    version_only_change(root, base, path)
                    or monty_presentation_only(root, base, path)
                ):
                    return False
            if any(
                path.startswith(directory + "/") for directory in directories
            ) and not report_change(line, directories):
                return False
    return True


def measured_renderer(root: Path, sha: str, path: str) -> dict:
    """Render immutable reports with the presentation code used to measure them."""
    source = git(root, "show", f"{sha}:{path}")
    namespace = {"__name__": "benchmark_recorded_renderer"}
    exec(compile(source, path, "exec"), namespace)
    return namespace


def verify_campaign(
    root: Path, payload: dict, path: Path, module, directories: set[str]
) -> None:
    campaign_id = payload.get("campaign_id")
    if payload.get("schema") != module.CAMPAIGN_SCHEMA:
        raise EvidenceError("invalid campaign schema")
    if not isinstance(campaign_id, str) or not re.fullmatch(
        r"\d{8}T\d{6}Z-rand-m5", campaign_id
    ):
        raise EvidenceError("invalid controlled-host campaign id")
    if (
        path.name != f"{campaign_id}.campaign.json"
        or payload.get("report_html") != f"{campaign_id}.html"
    ):
        raise EvidenceError("campaign filenames do not match their id")
    try:
        when = datetime.strptime(payload["utc"], "%Y-%m-%dT%H:%M:%SZ")
    except (KeyError, TypeError, ValueError) as exc:
        raise EvidenceError("invalid campaign UTC") from exc
    if campaign_id != when.strftime("%Y%m%dT%H%M%SZ-rand-m5"):
        raise EvidenceError("campaign id does not match UTC")
    if (
        payload.get("host") != "rand-m5"
        or payload.get("cargo_profile") != "release"
        or payload.get("harness") != "crates/sc-cron/tests/sc_compose_bench.rs"
        or not str(payload.get("rustc", "")).startswith(f"rustc {RUSTC_VERSION} ")
        or payload.get("python_sc_compose") is not True
        or not str(payload.get("sc_compose_cli_version", "")).startswith("sc-compose ")
        or not module.compose_version_supported(
            str(payload.get("sc_compose_cli_version", "")).removeprefix("sc-compose ")
        )
        or not module.compose_version_supported(
            str(payload.get("python_sc_compose_version", ""))
        )
    ):
        raise EvidenceError("wrong host, profile, harness, or tool metadata")
    raw_cases = payload.get("cases")
    if (
        not isinstance(raw_cases, list)
        or len(raw_cases) != len(CASES)
        or any(not isinstance(case, dict) for case in raw_cases)
        or {case.get("id") for case in raw_cases} != CASES
    ):
        raise EvidenceError("campaign must contain all five unique required cases")
    baselines = module.load_baselines()
    expected = module.annotate_cases(raw_cases, baselines)
    for recorded, recomputed in zip(raw_cases, expected):
        if (
            recorded.get("skipped") is not False
            or recorded.get("skip_reason") is not None
            or type(recorded.get("timed_iters")) is not int
            or recorded["timed_iters"] <= 0
            or not positive_number(recorded.get("ms_per_run"))
            or not positive_number(recorded.get("total_ms"))
        ):
            raise EvidenceError("case skipped or has invalid numeric measurements")
        if not math.isclose(
            recorded["total_ms"] / recorded["timed_iters"],
            recorded["ms_per_run"],
            rel_tol=1e-5,
            abs_tol=1e-5,
        ):
            raise EvidenceError("case totals do not match per-run measurements")
        floor = recomputed["max_ms_per_run"]
        if floor is not None and not positive_number(floor):
            raise EvidenceError("invalid current baseline")
        if (
            recorded.get("max_ms_per_run") != floor
            or recorded.get("status") != recomputed["status"]
        ):
            raise EvidenceError("case status does not match current baselines")
    if payload.get("status") != module.campaign_status(expected) or payload.get(
        "status"
    ) not in {"PASS", "MEASURED"}:
        raise EvidenceError(
            "campaign is not complete and accepted by current baselines"
        )
    module.validate_gate(payload)
    actual_html = (path.parent / payload["report_html"]).read_bytes()
    renderer = measured_renderer(
        root, payload["git_sha"], "scripts/benchmark/render_report.py"
    )
    if actual_html != renderer["render_campaign_html"](payload).encode("utf-8"):
        raise EvidenceError(
            "HTML twin differs from complete canonical campaign rendering"
        )


def verify(
    root: Path = ROOT, tag: str | None = None, require_sqlite: bool = True
) -> list[str]:
    if not tag or not re.fullmatch(
        r"prerelease/v(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", tag
    ):
        raise EvidenceError(
            "specify the ancestral prerelease tag, e.g. --tag prerelease/v0.5.0"
        )
    tag_commit = git(
        root, "rev-parse", "--verify", f"refs/tags/{tag}^{{commit}}"
    ).strip()
    if not is_ancestor(root, tag_commit, "HEAD"):
        raise EvidenceError("prerelease tag is not an ancestor of release HEAD")
    if git(root, "status", "--porcelain", "--untracked-files=no").strip():
        raise EvidenceError("tracked working tree/index must match committed HEAD")
    subsystems = sorted((root / "scripts/benchmark").glob("*/campaign.py"))
    if not subsystems:
        raise EvidenceError("no benchmark subsystems registered")
    directories = {
        f"site/reports/benchmark-{script.parent.name}" for script in subsystems
    }
    if require_sqlite:
        directories.add("site/reports/benchmark-sqlite")
    accepted = []
    for script in subsystems:
        if script.parent.name != "monty":
            raise EvidenceError(
                f"release evidence contract required for subsystem {script.parent.name}"
            )
        spec = importlib.util.spec_from_file_location(
            "release_evidence_campaign", script
        )
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        report_dir = root / "site/reports" / f"benchmark-{script.parent.name}"
        tracked = set(
            git(root, "ls-files", "--", str(report_dir.relative_to(root))).splitlines()
        )
        if not report_dir.is_dir() or not tracked:
            raise EvidenceError("committed benchmark reports are missing")
        if any(
            str(path.relative_to(root)) not in tracked
            for path in report_dir.iterdir()
            if path.is_file()
        ):
            raise EvidenceError("untracked benchmark report evidence must be committed")
        if any(path.is_symlink() for path in report_dir.iterdir()):
            raise EvidenceError("report evidence must be regular files")
        index = report_dir / "index.html"
        if not index.is_file():
            raise EvidenceError("Monty report index is missing")
        index_text = index.read_text(encoding="utf-8")
        for campaign in report_dir.glob("*.campaign.json"):
            if campaign.name not in index_text:
                raise EvidenceError("Monty report index is stale")
        for path in sorted(report_dir.glob("*.campaign.json"), reverse=True):
            payload = module.load_json(path)
            if not source_equivalent(
                root, payload.get("git_sha"), directories, tag_commit, "monty"
            ):
                continue
            tag_tree = set(
                git(
                    root,
                    "ls-tree",
                    "-r",
                    "--name-only",
                    tag_commit,
                    "--",
                    str(path.relative_to(root)),
                ).splitlines()
            )
            if str(path.relative_to(root)) in tag_tree:
                raise EvidenceError(
                    "campaign must be committed after the prerelease tag"
                )
            for attempt_path in report_dir.glob("*.attempt.json"):
                # Campaign IDs have only second precision. A same-second attempt
                # cannot be ordered reliably, so fail closed on that tie.
                if attempt_path.name[:15] < path.name[:15]:
                    continue
                attempt = module.load_json(attempt_path)
                if attempt.get("interrupted") is True:
                    continue
                if source_equivalent(
                    root, attempt.get("git_sha"), directories, tag_commit, "monty"
                ):
                    raise EvidenceError(
                        f"a same-second or newer applicable Monty attempt is incomplete: {attempt_path.name}"
                    )
            # Choose the newest applicable run BEFORE accepting its result.
            # Never hide a later failure by falling back to an older success.
            try:
                verify_campaign(root, payload, path, module, directories)
            except (
                module.CampaignError,
                module.ReportError,
                OSError,
                ValueError,
                TypeError,
                KeyError,
            ) as exc:
                raise EvidenceError(
                    f"latest applicable campaign {path.name}: {exc}"
                ) from exc
            accepted.append(
                f"{path.relative_to(root)} source={payload['git_sha']} status={payload['status']}"
            )
            break
        else:
            raise EvidenceError(
                "no applicable reviewed-build evidence: release source differs from measured source"
            )
    if require_sqlite:
        accepted.append(verify_sqlite(root, tag_commit, directories))
    return accepted


def verify_sqlite(root: Path, tag_commit: str, directories: set[str]) -> str:
    report_dir = root / "site/reports/benchmark-sqlite"
    if not report_dir.is_dir():
        raise EvidenceError("committed SQLite benchmark reports are missing")
    tracked = set(
        git(root, "ls-files", "--", str(report_dir.relative_to(root))).splitlines()
    )
    for path in report_dir.iterdir():
        if path.is_symlink() or (
            path.is_file() and str(path.relative_to(root)) not in tracked
        ):
            raise EvidenceError(
                "SQLite report evidence must be committed regular files"
            )
    policy = root / "scripts/benchmark/sqlite/paired.py"
    loader = importlib.machinery.SourceFileLoader("sqlite_campaign_policy", str(policy))
    spec = importlib.util.spec_from_loader(loader.name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    for path in sorted(report_dir.glob("*.campaign.json"), reverse=True):
        try:
            payload = json.loads(path.read_text(encoding="utf-8"))
            commits = payload.get("commits")
            if not isinstance(commits, dict) or not isinstance(
                commits.get("sc-runtime"), str
            ):
                raw_name = payload.get("raw_samples")
                expected_name = path.name.replace(".campaign.json", ".samples.jsonl")
                if (
                    raw_name == expected_name
                    and (report_dir / raw_name).is_file()
                    and not (report_dir / raw_name).read_text(encoding="utf-8").strip()
                ):
                    continue  # setup failed before any sample was collected
                raise EvidenceError("SQLite measurement lacks source provenance")
            sha = commits["sc-runtime"]
            if not source_equivalent(root, sha, directories, tag_commit, "sqlite"):
                continue
            if payload.get("interrupted") is True and payload.get("passed") is False:
                continue  # Retained for audit; it is not a completed measurement.
            if str(path.relative_to(root)) in set(
                git(
                    root,
                    "ls-tree",
                    "-r",
                    "--name-only",
                    tag_commit,
                    "--",
                    str(path.relative_to(root)),
                ).splitlines()
            ):
                raise EvidenceError(
                    "SQLite campaign must be committed after the prerelease tag"
                )
            if (
                payload.get("controlled_host") is not True
                or payload.get("account") != "atmbench"
                or str(payload.get("host", "")).split(".")[0] != "rand-m5"
                or not str(payload.get("rustc", "")).startswith(
                    f"rustc {RUSTC_VERSION} "
                )
            ):
                raise EvidenceError("SQLite campaign has incorrect host or toolchain")
            probes = payload["probes"]
            if (
                probes["runtime"]["revision"] != sha
                or probes["reference"]["revision"] != payload["commits"]["atm-core"]
            ):
                raise EvidenceError(
                    "SQLite probe source revisions do not match the campaign"
                )
            if any(
                not re.fullmatch(r"[0-9a-f]{64}", probes[side]["sha256"])
                for side in ("runtime", "reference")
            ):
                raise EvidenceError("SQLite probe binary hashes are invalid")
            if payload["commits"]["atm-core"] != module.REFERENCE_SHA:
                raise EvidenceError(
                    "SQLite reference source differs from the pinned reference"
                )
            if payload.get("passed") is not True or set(payload["cases"]) != set(
                module.CASES
            ):
                raise EvidenceError("SQLite campaign is incomplete or failed")
            raw_name = payload["raw_samples"]
            if raw_name != path.name.replace(".campaign.json", ".samples.jsonl"):
                raise EvidenceError(
                    "SQLite sample filename does not match its campaign"
                )
            lines = (report_dir / raw_name).read_text(encoding="utf-8").splitlines()
            observed = []
            last_time = None
            for line in lines:
                sample = json.loads(line)
                timestamp = datetime.fromisoformat(sample.pop("observed_at_utc"))
                if timestamp.utcoffset() is None or (
                    last_time is not None and timestamp < last_time
                ):
                    raise EvidenceError("SQLite sample timestamps are invalid")
                last_time = timestamp
                observed.append(sample)
            expected_order = [
                (case, index) for case in module.CASES for index in range(20)
            ]
            if [
                (row.get("case"), row.get("execution_index")) for row in observed
            ] != expected_order:
                raise EvidenceError("SQLite raw sample order is invalid")
            for case in module.CASES:
                samples = {side: [] for side in module.SIDES}
                for sample in (row for row in observed if row.get("case") == case):
                    side = sample.get("side")
                    repetition = sample.get("repetition")
                    if (
                        side not in samples
                        or type(repetition) is not int
                        or not 0 <= repetition < 10
                    ):
                        raise EvidenceError("SQLite sample identity is invalid")
                    expected_side_index = (
                        module.SIDES.index(side)
                        if repetition % 2 == 0
                        else 1 - module.SIDES.index(side)
                    )
                    if (
                        sample.get("execution_index")
                        != 2 * repetition + expected_side_index
                        or sample.get("seconds", 0) < 20
                    ):
                        raise EvidenceError(
                            "SQLite sample ordering or duration is invalid"
                        )
                    samples[side].append(sample)
                recorded = payload["cases"][case]
                if module.verdict(case, samples) != recorded or not recorded["passed"]:
                    raise EvidenceError(
                        f"SQLite {case} results do not match the recorded samples"
                    )
            html_path = report_dir / path.name.replace(".campaign.json", ".html")
            renderer = measured_renderer(
                root, sha, "scripts/benchmark/sqlite/render.py"
            )
            expected_html = renderer["campaign_html"](payload, path.name, raw_name)
            if (
                not html_path.is_file()
                or html_path.read_text(encoding="utf-8") != expected_html
            ):
                raise EvidenceError("SQLite HTML report differs from campaign JSON")
            index = report_dir / "index.html"
            if not index.is_file():
                raise EvidenceError("SQLite report index is missing")
            if any(
                campaign.name not in index.read_text(encoding="utf-8")
                for campaign in report_dir.glob("*.campaign.json")
            ):
                raise EvidenceError("SQLite report index is stale")
            return f"{path.relative_to(root)} source={sha} status=PASS"
        except EvidenceError:
            raise
        except (OSError, ValueError, KeyError, TypeError) as exc:
            raise EvidenceError(f"invalid SQLite campaign {path.name}: {exc}") from exc
    raise EvidenceError("no applicable SQLite evidence for the prerelease source")


def verify_ancestral(root: Path = ROOT, require_sqlite: bool = True) -> list[str]:
    """Use the newest ancestral prerelease with applicable post-tag evidence."""
    tags = git(root, "tag", "--merged", "HEAD", "--list", "prerelease/v*").splitlines()
    versions = []
    for tag in tags:
        match = re.fullmatch(
            r"prerelease/v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", tag
        )
        if match:
            versions.append((tuple(map(int, match.groups())), tag))
    if not versions:
        raise EvidenceError("no ancestral prerelease tag found")
    newest_tag = max(versions)[1]
    expected_tag = f"prerelease/v{_workspace_version(root, 'HEAD')}"
    if newest_tag != expected_tag:
        raise EvidenceError(
            f"release version must match the newest ancestral prerelease: expected {newest_tag}, workspace implies {expected_tag}"
        )
    failures = []
    for _, tag in sorted(versions, reverse=True):
        try:
            return [f"prerelease={tag}", *verify(root, tag, require_sqlite)]
        except EvidenceError as error:
            failures.append(f"{tag}: {error}")
    raise EvidenceError(
        "no ancestral prerelease has valid evidence: " + "; ".join(failures)
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--tag",
        help="specific ancestral prerelease tag; default selects an applicable ancestral tag",
    )
    args = parser.parse_args()
    try:
        receipts = verify(tag=args.tag) if args.tag else verify_ancestral()
        for receipt in receipts:
            print(f"benchmark evidence verified: {receipt}")
        return 0
    except Exception as exc:
        print(f"benchmark evidence: FAIL: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
