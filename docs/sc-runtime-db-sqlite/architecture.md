# sc-runtime-db-sqlite Architecture

**Status:** Proposed on 2026-12-05 for the phase-g reset (bead run-m9jg). Decision: ADR-RUN-0023 in `docs/architecture.md`. Requirements: [requirements.md](requirements.md).

## What this crate is

The SQLite implementation of the storage traits of `sc-storage`. Its SQLite code is a copy of atm-core's SQLite storage (the `SharedDb` writer, reader pool and connection policy) at atm-core commit `08db61f4`, brought into this repository as commit `4aee24a`.

## Source of truth

The copied code is the design. This file does not restate it: a description written beside the code becomes a second source that drifts. A difference from the copy is made only for a requirement in [requirements.md](requirements.md) and is listed here, with its reason, by the change that makes it.

## Differences from the copy

None yet. The first are the items of the approved phase-g plan.

## Dependencies

The copy at atm-core `08db61f4` requires `tracing` for reader and writer diagnostics (including worker shutdown and writer warnings), `sc-lint-attributes` for the copied writer's single dedicated-runtime allowance, and `serde` derive for the private `AtmError`/error-code serialization contract. These are live copied dependencies. The planned wave-3 typed-error replacement removes `serde` only after its final private error use leaves. `rusqlite` supplies native SQLite with `bundled`, `hooks` and `cache` features and default features disabled; version 0.43 retains the native-library security floor and resolves alongside SQLx 0.9.1. Tokio drives bounded queues, replies, deadlines and the dedicated writer runtime; `sc-storage` owns the consumer traits and public error type. `tempfile`, `serde_json` and Tokio test utilities are test dependencies.
