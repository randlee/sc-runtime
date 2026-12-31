# Requirement: Event payloads are typed per kind

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0028: Event payloads are typed per kind

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST define each event payload as one variant of a typed enum with one variant per event kind.

### Rationale

D7.10 replaces untyped JSON payloads, so clients and the store share one checked shape per event kind.

### Success Criteria

**Acceptance Criteria:**

- [ ] The public API snapshot shows the event payload as an enum, and no event payload field has type `serde_json::Value`.
