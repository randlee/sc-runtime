# Requirement: A project generated without a presentation has none of its files or dependencies

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0337: A project generated without a presentation has none of its files or dependencies

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- A project generated with `ui` equal to `none` MUST contain no file of the UI and no file of the desktop shell.
- A project generated with `mcp_app` equal to `false` MUST contain no file of the MCP App View.
- A generated manifest MUST NOT list a dependency that only a presentation not selected by the answers needs.

### Rationale

Rand 19 Dec: the HTTP UI and the MCP App are each optional (ANC-022, ANC-033). This replaces PRD-UI-12 (byte identity with 0.6.0), which Rand dropped.

### Success Criteria

**Acceptance Criteria:**

- [ ] Generating `none.json`, `sqlite-mcp.json` and `sqlite-no-mcp.json` produces no `ui/` directory, no `crates/desktop/` directory and no `view` file.
- [ ] No manifest of those projects names `tauri`, `sc-runtime-ui` or `@modelcontextprotocol/ext-apps`.

### Related Documents

**Requirements:**

- REQ-RUN-0334

**External References:**

- docs/plans/phase-j/anchors.md: ANC-022, ANC-033 (PRD-UI-12 replaced)