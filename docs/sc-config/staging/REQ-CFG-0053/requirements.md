# Requirement: Dotenv diagnostic value secrecy

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CFG-0053: Dotenv diagnostic value secrecy

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Dotenv errors MUST limit input-derived information in their `Display` output to the file path, line number and variable name; variable values are excluded.
- Dotenv errors MUST limit input-derived information in their `Debug` output to the file path, line number and variable name; variable values are excluded.
- Dotenv errors MUST limit input-derived information in their fields to the file path, line number and variable name; variable values are excluded.

### Rationale

A malformed or unreadable dotenv file must be diagnosable without disclosing its variable values.

### Success Criteria

- With distinct sentinel variable values in a malformed `.env` file, inspect the returned error fields and its `Display` and `Debug` output: none contains a variable value or input-derived information beyond path, line number and variable name.
