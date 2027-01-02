# Requirement: Returned configuration value immutability

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## NFR-CFG-0009: Returned configuration value immutability

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- A configuration value returned by `sc-config` MUST remain unchanged when a source file changes.

### Rationale

A returned value is a snapshot for its caller. A caller may explicitly load configuration again to obtain updated contents; this does not mutate the earlier value. Directory cache freshness checking is specified separately by REQ-CFG-0048.

### Success Criteria

1. Load configuration from `default.json`, rewrite that file with a different value, and assert that the value returned by the first load is unchanged.
2. Explicitly load again and assert that the new result contains the changed value while the first result still contains its original value.
