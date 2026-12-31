# Requirement: HTTP listener doctor check

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RT-0045: HTTP listener doctor check

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-runtime MUST report whether its HTTP listener is bound and serving through a doctor check.

### Rationale

The doctor findings expose the HTTP listener state.

### Success Criteria

For controlled bound and serving states of the HTTP listener, the doctor finding reports the corresponding state.
