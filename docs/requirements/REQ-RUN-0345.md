# Requirement: api-types request structs are the only declaration of request fields

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0345: api-types request structs are the only declaration of request fields

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The generated CLI MUST declare no request field by hand; each command's arguments MUST come from the `clap::Args` derive of its `api-types` request struct, behind a `cli` feature.
- A request field marked with the libraries' own skip attributes (`#[arg(skip)]`, `#[serde(skip)]` or `#[schemars(skip)]`) MUST be absent from that surface's schema or help and present on the other surfaces.

### Rationale

Rand 18 Dec: 'a6 produces a ssot and reduces chance of user error, as long as you can block items that aren't shared.' Issue #434.

### Success Criteria

**Acceptance Criteria:**

- [ ] `crates/cli/src` declares no `#[arg]` for a request field.
- [ ] A test field with `#[arg(skip)]` is absent from `--help` and present in `api/openapi.json`.
- [ ] A test field with `#[serde(skip)]` and `#[schemars(skip)]` is absent from `api/openapi.json` and `api/mcp-tools.json`.

### Related Documents

**Requirements:**

- REQ-RUN-0201
- REQ-RUN-0341

**External References:**

- docs/plans/phase-j/anchors.md: ANC-007, ANC-031 (#434)