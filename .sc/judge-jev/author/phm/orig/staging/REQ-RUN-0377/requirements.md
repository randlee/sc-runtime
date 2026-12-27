# Requirement: `sc-command` does not depend on `sc-cron`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0377: `sc-command` does not depend on `sc-cron`

**Status:** Active  

### Requirement Statement

**MUST NOT statements:**

- `sc-command` MUST NOT depend on `sc-cron`.

### Rationale

This record holds the rule "No reverse core command/runtime edge is allowed", split out of [REQ-RUN-0001](../REQ-RUN-0001/requirements.md). It was added on 2026-11-02 for the planned cron command adapter crate; phase-h removed that crate and made the cron commands `sc-cron` methods ([ADR-RUN-0025](../../architecture.md)). `sc-cron` depends on `sc-command`, so an edge from `sc-command` or `sc-runtime` to `sc-cron` would point the reverse way. The boundary manifests forbid both edges. The `sc-runtime -> sc-cron` half of the rule is owned by [REQ-CRON-0001](../../sc-cron/requirements.md) statement 2 ("The `Cargo.toml` of the `sc-runtime` crate MUST NOT list `sc-cron` as a dependency"); this record owns the `sc-command -> sc-cron` half. `sc-observability` and `sc-observability-otlp` are not workspace members; `cargo tree` enforces those edges, because sc-lint 0.8.0 rejects a forbidden edge whose target is absent.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-command -e normal` lists no `sc-cron`.
- [ ] `boundaries/sc-command/sc-command.toml` forbids `sc-command -> sc-cron`.

### Related Documents

- [REQ-RUN-0001](../REQ-RUN-0001/requirements.md) - the workspace and its members.
- [REQ-RUN-0381](../REQ-RUN-0381/requirements.md) - the boundary manifests.
- [REQ-CRON-0001](../../sc-cron/requirements.md) - statement 2 owns `sc-runtime -> sc-cron`.

---
