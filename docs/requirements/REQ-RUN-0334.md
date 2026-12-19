# Requirement: Wizard answers `ui` and `mcp_app` include or exclude whole files

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0334: Wizard answers `ui` and `mcp_app` include or exclude whole files

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The wizard answers `ui` (`none`, `web` or `web-desktop`; default `none`) and `mcp_app` (boolean; default `false`) MUST each include or exclude whole files of the generated project.
- An answers object with `mcp_app` true and `mcp` false, or with `mcp_app` true and `ui` equal to `none`, MUST fail answers validation before generation.

### Rationale

The PRD makes each presentation optional per app (PRD-UI-09). Whole-file selection keeps every generated file valid on its own (REQ-RUN-0303 item 3). The MCP App View is the web UI built as one file and is served by the `/mcp` handler, so it needs both.

### Success Criteria

**Acceptance Criteria:**

- [ ] `wizard/answers.schema.json` lists `ui` and `mcp_app` with the stated values and defaults, and the `if`/`then` rule for `mcp_app`.
- [ ] Each file of the UI, desktop shell and MCP App View appears in a conditional `ignore` list of `template/cargo-generate.toml`.
- [ ] The key-set test of REQ-RUN-0402 passes with the two new keys.
- [ ] The invalid-answers test fails validation for `mcp_app` true with `mcp` false and for `mcp_app` true with `ui` `none`.

### Related Documents

**Requirements:**

- REQ-RUN-0303
- REQ-RUN-0401
- REQ-RUN-0402

**External References:**

- docs/plans/phase-j/anchors.md: ANC-016, ANC-022, ANC-033 (PRD-UI-09)