# Requirement: Monty merged environment access

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0020: Monty merged environment access

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-invoke MUST give Monty read-only access to the merged environment map for each selected environment-source option.

### Rationale

Monty jobs need the resolved environment regardless of which source option the job uses, without allowing the script to change that map.

### Success Criteria

- For map, map+dotenv and map+config, a Monty job can read the resolved entries and cannot change the supplied map.
