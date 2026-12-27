# Requirement: No hard-coded TCP port in the template or the library crates

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0358: No hard-coded TCP port in the template or the library crates

**Status:** Active  

### Requirement Statement

TCP ports come from project configuration. Port ranges are allocated per project in the synaptic-canvas port registry.

**MUST statements:**

- If the template renders a default TCP port into `config/default.json`, that port MUST be in the range registered for the project in the synaptic-canvas port registry.

**MUST NOT statements:**

- A file under `template/` or a non-test source file of the four library crates MUST NOT contain a numeric TCP port literal, other than a registered default port in `template/config/default.json`.

### Rationale

Each project has its own registered port range, so a port written into shared code would collide between projects.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspect `template/` and the non-test source of the four library crates in the `randlee/sc-runtime` repository: no numeric TCP port literal appears (once the default-port question is decided in favour of a default, the one registered value in `template/config/default.json` is exempt).

### Dependencies

**Related:**

- REQ-RUN-0301

### Implementation Notes

Open question: whether v0.1 renders a default TCP port into `config/default.json` is not decided.

### Related Documents

Split from REQ-RUN-0301 on 2026-12-19.
