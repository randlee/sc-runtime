# Significant decisions

One line each: decision, source. Full text is at the source; do not reopen without a new owner decision.

| Decision | Source |
|---|---|
| Multi-consumer scaffolding framework; crates + template, not an app | `docs/framework-charter.md` |
| Upgradeability divides crate from template | `docs/architecture.md` |
| Public API grows only with Rand's approval; snapshot CI gate | `docs/architecture.md` crate boundaries decision |
| Keep `sc-runtime-db-sqlite` | `exception.yaml` X1 (Rand 2026-12-01) |
| Keep `CanonicalLog` until issue #97 | `exception.yaml` X2 |
| Scaffolding complete out of the box, documented extensibility, clear upgrade path | Rand 2026-12-19 |
| CLI is an HTTP client; `Ops::add` builds route, utoipa path and rmcp tool only (no clap in sc-command) | Rand 2026-12-19, bead run-phase-j.4 (C) |
| Claude Desktop checks never block a sprint | Rand 2026-12-19, bead run-phase-j.11 |
| Template variation by `#[cfg(feature)]` (`ui-desktop`, `mcp-app`); Liquid only in Cargo.toml | Rand 2026-12-19, run-phase-j.7 (C) |
| Store migrations via `sqlx::migrate!`; schema snapshots under `schema/widgets/` | run-phase-j.5, run-phase-j.6 |
| Committed port map; wizard refuses mapped ports | run-phase-j.3 |
| Decisions during a phase: architect decides, records, reports; never blocks | Rand 2026-12-15 (hexide-bd-architect step 6) |
| Plan sprint shape: not one sprint per requirement | Rand 2026-12-19 |
| Release version 0.7.0 for every crate and the npm package (D9) | Rand 2026-12-19 |
| INPUT.INVALID envelope for malformed input in sc-runtime (j-2) | Rand 2026-12-19 (keep) |
| j-A stays one sprint | Rand 2026-12-19 (keep) |
| Claude Desktop is tested by Rand; no planned work waits for it | Rand 2026-12-19 |
| Generated package names are `<project>-<dir>` (publishable) | Rand 2026-12-19 (run-mvsh) |
| Real example app `sc-runtime-bd-example` over beads issues, generated from 0.7.0; template keeps `widget` | Rand 2026-12-19 (run-phase-j.10.2) |
