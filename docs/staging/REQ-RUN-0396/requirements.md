# Requirement: The repository and its published crates are MIT licensed

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-27
**Owner:** pyr

---

## REQ-RUN-0396: The repository and its published crates are MIT licensed

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-23
**Owner:** pyr

### Requirement Statement

Split from [REQ-RUN-0002](requirements.md) on 2026-12-23 in phase-l (owner
ruling pyr, [ADR-RUN-0034](architecture.md)). The MIT licence was decided by
the owner on 2026-09-20; phase-l extends it to `sc-script`. It applies to each published runtime crate. Amended 2026-12-27 (owner, phase-m, ANC-006; ruling pyr R2): the published runtime crates are `sc-command`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-script`, `sc-config`, `sc-cron`, `sc-transport`, `sc-runtime` and `sc-runtime-desktop`; before phase-m they were `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron` and `sc-script`.

This says nothing about the licence of a generated project, which is a
generation option ([REQ-RUN-0401](requirements.md)): the generator is also
used for projects that are not MIT licensed and not open source.

Open question: whether each crate directory also ships its own copy of the
licence file is not decided.

**MUST statements:**

- The `license` field of each published runtime crate MUST be `MIT`.
- The repository's `LICENSE` file MUST be the MIT licence text.

### Rationale

The owner decided on 2026-09-20 that this repository and every crate it
publishes are MIT licensed.

### Success Criteria

1. Each `crates/<crate>/Cargo.toml` of a published runtime crate resolves
   `license` to `MIT` (directly or through `license.workspace = true`).
2. The repository root `LICENSE` file is the MIT licence text.
