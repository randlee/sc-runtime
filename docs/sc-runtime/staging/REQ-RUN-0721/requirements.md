# Requirement: Daemon composition registers dotenv and config env sources

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RUN-0721: Daemon composition registers dotenv and config env sources

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The generated daemon composition MUST register a dotenv env source built on `DirectoryCache` as a built-in env source.
- The generated daemon composition MUST register a config env source built on `DirectoryCache` as a built-in env source.

### Rationale

D6: sc-config cannot depend on sc-invoke and sc-cron must not depend on sc-config, so these two sources are small adapters in the template's daemon composition that the consumer can edit.

### Success Criteria

**Acceptance Criteria:**

- [ ] A generated project test runs a job in a temp directory with a `.env` file and a declared config `env` table and observes both values through the two registered sources.
