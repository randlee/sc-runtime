# Requirement: A generated project registers every operation once and exposes it on all three surfaces

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0346: A generated project registers every operation once and exposes it on all three surfaces

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- A generated project MUST register every operation only through one call of the typed `ops.add` function of `sc-command`.
- A generated project MUST expose every operation on every enabled surface by default.
- A generated project MUST allow an operation to be removed from one surface by changing only that operation's `Surfaces` value.
- A generated project MUST allow a custom call to be added to one surface without adding it to the other surfaces.

### Rationale

Rand 18 Dec: parity is the default; any interface can opt out or add customised calls after scaffolding. A hand-written `#[tool]` attribute or route is a second registration path, which the `ops.add` obligation excludes. Rand: 'I would prefer build errors', so a type mismatch is caught where `ops.add` is called (the compile-fail test belongs to sc-command).

### Success Criteria

**Acceptance Criteria:**

- [ ] `rg '#\[tool' crates/daemon/src` and `rg 'routes!' crates/daemon/src` find nothing in a generated project.
- [ ] Setting one operation's `Surfaces` to exclude MCP removes it from `api/mcp-tools.json` and leaves it in `api/openapi.json` and the CLI help.
- [ ] The generated project documents where a custom call is added.

### Related Documents

Extends REQ-RUN-0201 (one operation, three surfaces, one service function) in `docs/requirements.md` and uses the name constant of REQ-RUN-0341 in `docs/staging/REQ-RUN-0341/requirements.md`. Phase J anchors ANC-008, ANC-021, ANC-023 and ANC-024 (issue #432) in `docs/plans/phase-j/anchors.md`.

**External References:**

- [Phase J anchors](../../plans/phase-j/anchors.md) — ANC-008, ANC-021, ANC-023, ANC-024 (#432)
