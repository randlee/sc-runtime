# Requirement: Configuration values used as environment variables

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CFG-0051: Configuration values used as environment variables

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The `map+config` source MUST inject only the declared `env` table of string keys and values as configuration-derived environment variables.

### Rationale

An explicit environment table prevents unrelated configuration values from becoming environment variables.

### Success Criteria

Given configuration containing a declared `env` table and values outside that table, the configuration-derived environment variables match the table and exclude the other values.
