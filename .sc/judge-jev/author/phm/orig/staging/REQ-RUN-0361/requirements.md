# Requirement: Template options `ui` and `mcp_app` add the UI files

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0361: Template options `ui` and `mcp_app` add the UI files

**Status:** Active  

### Requirement Statement

Split from REQ-RUN-0303 item 1 (2026-12-19, phase-j). REQ-RUN-0334 owns the `ui` and `mcp_app` answers, their values and the rule that `mcp_app` `true` requires `mcp` and a `ui` other than `none`. The layout tree of REQ-RUN-0301 defers `ui/` and `crates/desktop/` to this record. That a project with `ui` equal to `none` contains no file of the UI or the desktop shell, and that a project with `mcp_app` equal to `false` contains no MCP App View file, is owned by REQ-RUN-0337. With `ui` other than `none` the project contains the browser parity test, owned by REQ-RUN-0335 (statement 1).

**MUST statements:**

- With `ui` equal to `web` or `web-desktop`, the generated project MUST contain `ui/`.
- With `ui` equal to `web-desktop`, the generated project MUST contain `crates/desktop/`.
- With `mcp_app` equal to `true`, the generated project MUST contain the MCP App View files.

### Rationale

Each presentation is optional per app, and selecting whole files keeps every generated file valid on its own.

### Success Criteria

**Acceptance Criteria:**

- [ ] Generating with `ui` `web` yields a project containing `ui/`.
- [ ] Generating with `ui` `web-desktop` yields a project containing `ui/` and `crates/desktop/`.
- [ ] Generating with `mcp_app` `true` (and `mcp` `true`, `ui` `web`) yields a project containing the MCP App View files.

### Dependencies

**Related:**

- REQ-RUN-0301
- REQ-RUN-0303
- REQ-RUN-0334
- REQ-RUN-0335
- REQ-RUN-0337