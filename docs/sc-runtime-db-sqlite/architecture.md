# sc-runtime-db-sqlite Architecture

**Status:** Proposed on 2026-12-05 for the phase-g reset (bead run-m9jg). Decision: ADR-RUN-0023 in `docs/architecture.md`. Requirements: [requirements.md](requirements.md).

## What this crate is

The SQLite implementation of the storage traits of `sc-storage`. Its SQLite code is a copy of atm-core's SQLite storage (the `SharedDb` writer, reader pool and connection policy) at atm-core commit `08db61f4`, brought into this repository as commit `4aee24a`.

## Source of truth

The copied code is the design. This file does not restate it: a description written beside the code becomes a second source that drifts. A difference from the copy is made only for a requirement in [requirements.md](requirements.md) and is listed here, with its reason, by the change that makes it.

## Differences from the copy

None yet. The first are the items of the approved phase-g plan.
