# Requirement: Configuration change notification API

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## NFR-CFG-0010: Configuration change notification API

**Status:** Proposed

### Requirement Statement

**MUST statements:**

1. sc-config in this release MUST return configuration only when a caller requests it.

### Rationale

D13.9: change notification is not built in this release and not forbidden (PRD-ENG-5), so the record states the built behaviour instead of a prohibition.

### Success Criteria

1. Inspection of the crate's public API finds that every way to obtain configuration is a call made by the caller.
