# Layers and crates

Authority: `docs/architecture.md` (named layers table; crate boundaries decision with `docs/api/<crate>.txt` snapshots and `cargo public-api` CI gate). Each crate's `boundaries/<crate>/` file and `docs/<crate>/` records govern it.

Dividing rule: anything that should improve across all projects is in a crate; anything a project will edit is in the template. Generated code cannot be upgraded after generation; a dependency can (`docs/architecture.md`, upgradeability).

Key edges (do not add sideways ones): sc-runtime -> sc-transport, sc-command; sc-cron -> sc-command, sc-storage (no sc-config, no sc-transport); sc-cron-commands -> sc-command, sc-cron; sc-runtime-db-sqlite -> sc-storage; sc-command -> none. The default CLI graph stays free of server stacks (ADR-RUN-0003).

Errors (phase m, ANC-002/004/005/011): `sc-error` (external, crates.io, `>=0.2.0`) is the bottom layer; every published crate and the template may depend on it directly, and errors cross crates as `sc_error::Error` via `?`. Extension crates `sc-error-http`, `sc-error-cli`, `sc-error-py` (crates) and `@synaptic-canvas/sc-error` (packages/sc-error-ts) depend only on sc-error (plus their own optional surface deps, e.g. axum behind a feature) and on no sc-runtime crate, so their ownership can move to the sc-error repository. sc-command -> sc-error-http (ErrorDocument); the generated CLI -> sc-error-cli (REQ-RUN-0709). Each crate's `boundaries/<crate>/` manifest gains these edges in its own wave sprint.

Public API: any added, removed or changed public item needs Rand's approval as a new version of the boundaries decision; CI fails on snapshot drift.
