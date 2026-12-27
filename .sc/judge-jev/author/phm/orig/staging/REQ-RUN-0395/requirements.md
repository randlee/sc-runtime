# Requirement: Each published crate is published separately in dependency order

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-23
**Last Updated:** 2026-12-27
**Owner:** pyr

---

## REQ-RUN-0395: Each published crate is published separately in dependency order

**Status:** Proposed
**Version:** 0.2.1
**Created:** 2026-12-23
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

Split from [REQ-RUN-0002](requirements.md) obligation 7 and its Phase B and
phase-l extensions on 2026-12-23 in phase-l (owner ruling pyr,
[ADR-RUN-0034](architecture.md)). It applies to each published runtime crate. Amended 2026-12-27 (owner, phase-m, ANC-006; ruling pyr R2): the published runtime crates are `sc-command`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-script`, `sc-config`, `sc-cron`, `sc-transport`, `sc-runtime` and `sc-runtime-desktop`; before phase-m they were `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron` and `sc-script`.

`sc-script` depends on the workspace crates `sc-command` and `monty-invoke`,
and optionally on the crates.io crate `pyo3` (ADR-RUN-0034).

Whether sc-runtime-db-sqlite is published is outside phase l; it is tracked by decision bead run-phase-l.34.

**MUST statements:**

- Each published runtime crate MUST be published to crates.io by its own `cargo publish -p <crate>` command.
- The publish order MUST place `sc-config`, `sc-transport`, `sc-command`, `sc-runtime` and `sc-cron` in that order.
- The publish order MUST place `sc-script` after `sc-command` and `monty-invoke`.

### Rationale

Publishing each crate on its own keeps the crates independent deliverables.
crates.io rejects a crate whose dependency is not yet published, so a crate
is published after the workspace crates it depends on. Amended 2026-12-24 (architect ruling, pyr): `sc-script` no longer depends on `sc-storage` or `sc-observability-types` (ADR-RUN-0034, REQ-RUN-0005), so `sc-storage` is removed from its publish order.

### Success Criteria

1. The authorized release runs one `cargo publish -p <crate>` per published
   runtime crate.
2. In `release/sc-publish-consumer-input.json`, the `publish_order` of
   `sc-config`, `sc-transport`, `sc-command`, `sc-runtime` and `sc-cron`
   increases in that order.
3. In the same file, the `publish_order` of `sc-script` is greater than that
   of `sc-command` and `monty-invoke`.
