# Requirement: The generated project ships an editable doctor surface

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RUN-0720: The generated project ships an editable doctor surface

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- A generated project MUST include a `doctor` subcommand in its CLI.
- The generated daemon MUST pass the configured skip list to the `doctor` operation.
- The generated daemon composition MUST register one example doctor check through the doctor registry.
- The example doctor check `ai.profiles_configured` MUST report a warning finding `no AI profiles are configured` when no AI profile is configured, and otherwise an ok finding `<n> AI profiles configured` giving only the profile count.

### Rationale

D5: the template gets an editable CLI `doctor` subcommand, a config skip list and one example consumer check that shows registration through the same public call the subsystems use.

### Success Criteria

**Acceptance Criteria:**

- [ ] The generated CLI `doctor` subcommand prints the example check's finding.
- [ ] Adding the example check's name to the skip list removes its finding from the output.
