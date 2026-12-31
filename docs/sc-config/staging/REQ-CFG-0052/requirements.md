# Requirement: Typed dotenv file failures

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CFG-0052: Typed dotenv file failures

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- When reading `<dir>/.env` fails because the path is a directory, access is denied, the file is otherwise unreadable, or its contents are not UTF-8, DotEnvSource MUST return a typed `CFG.READ` error carrying the file path.
- When `<dir>/.env` contains a malformed dotenv line, DotEnvSource MUST return a typed `CFG.PARSE` error carrying the file path and the malformed line number.

### Rationale

- Read failures and malformed dotenv syntax require distinguishable typed errors. A missing file produces an empty list under REQ-CFG-0046.

### Success Criteria

- Controlled directory, permission-denial, read-failure and non-UTF-8 inputs produce `CFG.READ` with the affected path.
- A malformed dotenv line produces `CFG.PARSE` with its path and line number.
