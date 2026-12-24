# Requirement: Wizard answers `ui` and `mcp_app` include or exclude whole files

**Status:** Proposed  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-23  
**Owner:** Rand Lee  

---

## REQ-RUN-0334: Wizard answers `ui` and `mcp_app` include or exclude whole files

**Status:** Proposed  

### Requirement Statement

The values and defaults of `ui` (`none`, `web` or `web-desktop`; default `none`) and `mcp_app` (boolean; default `false`) are listed in the option table of REQ-RUN-0401. The rule that an answers object with `mcp_app` `true` fails when `mcp` is `false` or `ui` is `none` is owned by REQ-RUN-0365. The general rule that options vary whole files is owned by REQ-RUN-0304.

**MUST statements:**

- Two projects generated from answers objects that differ only in `ui` MUST differ only by whole files that one project contains and the other does not.
- Two projects generated from answers objects that differ only in `mcp_app` MUST differ by whole files that one project contains and the other does not.
- Besides those whole files, two projects generated from answers objects that differ only in `mcp_app` MUST differ only at the permitted Liquid locations.

### Rationale

Amended 2026-12-23 in phase-l (architect ruling): the `mcp_app` variants also differ by the `pub mod view;` line of `crates/daemon/src/lib.rs`, a permitted Liquid location of REQ-RUN-0304 shipped in phase-j (`template/crates/daemon/src/lib.rs:21`).

The PRD makes each presentation optional per app (PRD-UI-09). Whole-file selection keeps every generated file valid on its own (REQ-RUN-0303 item 3). The MCP App View is the web UI built as one file and is served by the `/mcp` handler, so it needs both.

### Success Criteria

**Acceptance Criteria:**

- [ ] `wizard/answers.schema.json` lists `ui` and `mcp_app` with the stated values and defaults, and the `if`/`then` rule for `mcp_app`.
- [ ] Each file of the UI, desktop shell and MCP App View appears in a conditional `ignore` list of `template/cargo-generate.toml`.
- [ ] The key-set test of REQ-RUN-0402 passes with the two new keys.

### Related Documents

Related records: REQ-RUN-0303 (option effects), REQ-RUN-0304 (general whole-file rule), REQ-RUN-0365 (the `mcp_app` rejection rule), REQ-RUN-0401 (option table and schema), REQ-RUN-0402 (key-set test) and REQ-RUN-0337 (absence of UI files when `ui` is `none`). The anchors ANC-016, ANC-022 and ANC-033 (PRD-UI-09) in `docs/plans/phase-j/anchors.md`.

**External References:**

- [UI presentations PRD](../../plans/phase-j/ui-presentations-prd.md)
