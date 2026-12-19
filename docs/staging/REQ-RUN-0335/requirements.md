# Requirement: Generated parity test and type-drift check

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0335: Generated parity test and type-drift check

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- A generated project with `ui` other than `none` MUST include one parity test that sends one list of operations through each client adapter its answers enable to one test daemon and fails when the envelopes differ.
- A generated project with `ui` other than `none` MUST include a type-drift check that fails when its committed TypeScript types differ from the types regenerated from `api/openapi.json`.

### Rationale

PRD-UI-10 and ANC-017/ANC-032: operation behaviour is tested once in Rust; each presentation adds one parity check. ANC-019 requires the TypeScript types to come from the daemon's OpenAPI document, never by hand.

### Success Criteria

**Acceptance Criteria:**

- [ ] The parity test compares the http envelope with the mcp envelope when `mcp` is true and with the desktop bridge envelope when `ui` is `web-desktop`.
- [ ] Changing a field of an `api-types` struct without regenerating the TypeScript types fails the drift check.
- [ ] The drift check reads `api/openapi.json` of REQ-RUN-0342 and no second copy.

### Related Documents

The drift check reads the `api/openapi.json` that REQ-RUN-0342 ([file](../REQ-RUN-0342/requirements.md)) commits.

**External References:**

- [Phase J anchors](../../plans/phase-j/anchors.md) - ANC-017, ANC-019, ANC-032 (PRD-UI-10)
