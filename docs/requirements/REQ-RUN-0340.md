# Requirement: membership.toml is checked against the migrated schema of every engine

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0340: membership.toml is checked against the migrated schema of every engine

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The test suite of a generated project MUST fail when `membership.toml` disagrees with the schema that the pinned `tbls` reads from the migrated database of any engine.

### Rationale

Today `membership.toml` lists `local_notes`, `widgets.host_id` and `remote_audit`, and no migration creates them. Rand 18 Dec: tbls, not our own introspection. `membership.toml` stays a runtime input; it is checked, not derived.

### Success Criteria

**Acceptance Criteria:**

- [ ] Every engine of the layout is migrated from `migrations/` and read by the pinned `tbls` in the test.
- [ ] A table added to `membership.toml` and absent from the migrations fails the test.
- [ ] A table in the migrations and absent from both `shared` and `only_in` fails the test.

### Related Documents

**Requirements:**

- REQ-RUN-0339
- REQ-RUN-0327

**External References:**

- docs/plans/phase-j/anchors.md: ANC-005, ANC-028 (#437)