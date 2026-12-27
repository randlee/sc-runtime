# Requirement: No macro system of its own

**Status:** Active  
**Version:** 1.3.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## NFR-RUN-0205: No macro system of its own

**Status:** Active  

### Requirement Statement

**MUST NOT statements:**

- The framework source MUST NOT contain a crate with `proc-macro = true`, except `sc-record-attr` ([ADR-RUN-0001](../../architecture.md) point 4; decision run-phase-j.275).
- The framework source MUST NOT contain a `macro_rules!` macro that defines operations, routes or tools.

### Rationale

A macro system of its own would be code this project has to maintain and every generated project has to learn, where `rmcp`, `utoipa-axum` and `clap` already provide documented macros. The decision that standard designs are preferred is recorded in ADR-RUN-0008. Split from NFR-RUN-0003.

### Success Criteria

**Acceptance Criteria:**

- [ ] `grep -rln "proc-macro" --include=Cargo.toml crates template` prints exactly one path, `crates/sc-record-attr/Cargo.toml`. Amended 2026-12-27 (phase-m pass 2): the former criterion expected no match and contradicted the `sc-record-attr` exception.
- [ ] `grep -rn "macro_rules!" crates/*/src template` prints nothing, or every match is reviewed and found not to define operations, routes or tools.

### Dependencies

**Related:**

- NFR-RUN-0003
- NFR-RUN-0204

### Related Documents

ADR-RUN-0008 in `docs/architecture.md`.
