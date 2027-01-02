# Requirement: Dotenv parsing for an environment layer

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CFG-0046: Dotenv parsing for an environment layer

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `DotEnvSource::new(dir)` MUST return the captured environment pairs parsed from `<dir>/.env` using dotenvy's parse iterator, with substitutions resolved only from names earlier in that file, or an empty list when that file is missing.
**MUST NOT statements:**

- Parsing by `DotEnvSource` MUST NOT change the process environment.

### Rationale

The environment layer consumes captured pairs rather than process-wide mutations. Restricting substitution to earlier names in the same file keeps parsing independent of the ambient environment.

### Success Criteria

- A valid file produces its parsed name/value pairs, including quoted values.
- An absent file produces an empty list.
- Substitution resolves an earlier file name even when the process environment has a different value, and does not resolve a name solely from the process environment or a later file entry.
- The process environment is identical before and after parsing.
