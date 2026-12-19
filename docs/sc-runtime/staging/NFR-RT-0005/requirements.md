# Requirement: `sc-runtime` does not initialise logging or re-export `sc-observability`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## NFR-RT-0005: `sc-runtime` does not initialise logging or re-export `sc-observability`

**Status:** Active  

### Requirement Statement

Split from [NFR-RT-0002](../NFR-RT-0002/requirements.md), which owns the ban
on depending on `sc-observability` and `sc-observability-otlp`. The project's
`main.rs` initialises logging and injects the canonical logger contract from
`sc-observability-types`.

**MUST NOT statements:**

- sc-runtime MUST NOT initialise logging.
- sc-runtime MUST NOT re-export `sc-observability`.
- sc-runtime MUST NOT re-export `sc-observability-otlp`.

### Rationale

Observability is initialised directly by the project's `main.rs` with plain
values, so that neither this crate nor `sc-config` becomes unusable without
it ([ADR-RUN-0004](../../../architecture.md)).

### Success Criteria

1. A search of `crates/sc-runtime/src` (excluding `#[cfg(test)]` code) finds
   no call that installs a global logger or tracing subscriber.
2. A search of `crates/sc-runtime/src` finds no `pub use` of an
   `sc_observability` or `sc_observability_otlp` item.

---
