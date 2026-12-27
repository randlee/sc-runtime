# Requirement: api-types request structs are the only declaration of request fields

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0345: api-types request structs are the only declaration of request fields

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- Each argument of a generated CLI command MUST be declared only by the `clap::Args` derive of that command's `api-types` request struct.
- The `clap::Args` derive of an `api-types` request struct MUST be compiled only when the `cli` feature is enabled.
- A request field marked `#[arg(skip)]` MUST appear in every published description except the generated CLI's `--help`.
- A request field marked `#[serde(skip)]` and `#[schemars(skip)]` MUST appear in no published description except the generated CLI's `--help`.

### Rationale

Rand 18 Dec: 'a6 produces a ssot and reduces chance of user error, as long as you can block items that aren't shared.' Issue #434. The skip attributes are the libraries' own way to keep a field that is not shared off one surface.

### Success Criteria

**Acceptance Criteria:**

- [ ] `crates/cli/src` declares no `#[arg]` for a request field.
- [ ] A test field with `#[arg(skip)]` is absent from `--help` and present in `api/openapi.json`.
- [ ] A test field with `#[serde(skip)]` and `#[schemars(skip)]` is absent from `api/openapi.json` and `api/mcp-tools.json`.

### Related Documents

REQ-RUN-0201 in `docs/requirements.md` defines the three surfaces of an operation.

**Requirements:**

- REQ-RUN-0341

**External References:**

- [Phase J anchors](../../plans/phase-j/anchors.md) — ANC-007, ANC-031 (#434)
