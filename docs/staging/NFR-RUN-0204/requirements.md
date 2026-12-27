# Requirement: No registry, generator or portable query layer of its own

**Status:** Active  
**Version:** 1.1.2  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## NFR-RUN-0204: No registry, generator or portable query layer of its own

**Status:** Active  

### Requirement Statement

**MUST NOT statements:**

- Apart from the typed `ops.add` function of `sc-command`, the framework source MUST NOT contain a command or operation registry.
- The framework source MUST NOT contain a code generator of the project's own, including a generated Rust HTTP client.
- The framework source MUST NOT contain a portable query layer.

### Rationale

Each of these would be code this project has to maintain and every generated project has to learn, where a standard crate already does the job and is already documented. The decision that standard designs are preferred is recorded in ADR-RUN-0008. Split from NFR-RUN-0003. Phase-j intent A7 amends NFR-RUN-0003: the typed op-registration function `ops.add::<Req, Resp>(name, surfaces, handler)` in `sc-command`, under its `server` feature, builds the axum route, the utoipa path and the rmcp tool from one line through each library's builders, so it is not the forbidden registry (Rand 18 Dec, issue #432; Rand 19 Dec, decision run-phase-j.4). A portable query layer is read as ADR-RUN-0301 reads it: one SQL text run on several engines. The typed `Query` and `Filter` of `sc-storage`, which REQ-STO-0101, REQ-STO-0103 and REQ-STO-0109 require, are not that layer (pyr ruling, 19 Dec). Amended 2026-12-27 (phase-m, architect decision D15): sc-error-ts generates its TypeScript error type with the standard tool `json-schema-to-typescript`, a chosen crate of NFR-RUN-0003, so it is not a code generator of the project's own. Amended 2026-12-27 (phase-m pass 3): `Tx` reads of a `Query` are cited as REQ-STO-0109, split from REQ-STO-0104.

### Success Criteria

**Acceptance Criteria:**

- [ ] The `arch-qa` architecture review checks the public API of each of the four crates against ADR-RUN-0001 and reports no registry type and no generator.
- [ ] The `arch-qa` architecture review reports no abstraction in `crates/` or `template/` that runs one SQL text on more than one database engine.

### Dependencies

**Related:**

- NFR-RUN-0003
- NFR-RUN-0205

### Related Documents

ADR-RUN-0008, ADR-RUN-0001 and ADR-RUN-0301 in `docs/architecture.md`. `docs/plans/phase-j/intent.md` item A7 (#432).
