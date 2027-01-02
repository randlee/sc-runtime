# Requirement: The template registers a config doctor check

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RUN-0725: The template registers a config doctor check

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The generated daemon composition MUST register a doctor check that reports an error when the configuration for the daemon's cwd does not resolve.
- The check named `daemon.config` MUST report an ok finding `daemon configuration resolves` when that configuration resolves, and otherwise an error finding `daemon configuration does not resolve: <code>` that names only the resolution error's code.

**MUST NOT statements:**

- A `daemon.config` finding MUST NOT contain a configuration value.

### Rationale

D13.3: sc-config cannot depend on sc-command, so the template registers the config check; it is built in the template-ai track.

### Success Criteria

**Acceptance Criteria:**

- [ ] A generated project test with a malformed project configuration file sees the check report an error; with a valid file it reports ok.
