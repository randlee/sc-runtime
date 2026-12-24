# Requirement: Template option `mcp` renders or omits the MCP files

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-23  
**Owner:** Rand Lee  

---

## REQ-RUN-0359: Template option `mcp` renders or omits the MCP files

**Status:** Active  

### Requirement Statement

Split from REQ-RUN-0303 item 1 (2026-12-19, phase-j). REQ-RUN-0401 owns the `mcp` option and its type. This record owns the presence of `crates/daemon/src/mcp.rs`; REQ-RUN-0301 cites it. With `mcp` equal to `false` the three are omitted.

**MUST statements:**

- The generated project MUST contain `crates/daemon/src/mcp.rs` if and only if `mcp` is `true`.
- The `crates/daemon/src/lib.rs` of the generated project MUST contain the `pub mod mcp;` line if and only if `mcp` is `true`.
- The `crates/daemon/src/main.rs` of the generated project MUST contain a `.mcp(...)` call if and only if `mcp` is `true`.

### Rationale

A project generated without MCP carries no MCP module and no MCP registration, so it compiles without the MCP code path.

Amended 2026-12-23 in phase-l (architect ruling): the module line is `pub mod mcp;` in `crates/daemon/src/lib.rs`, where the shipped template has it (`template/crates/daemon/src/lib.rs:6`), matching REQ-RUN-0304.

### Success Criteria

**Acceptance Criteria:**

- [ ] Generating from `wizard/fixtures/sqlite-mcp.json` (`db` `sqlite`, `mcp` `true`) yields a project containing `crates/daemon/src/mcp.rs` in which `just lint` and `just test` exit 0.
- [ ] Generating from the fixture with `db` `sqlite` and `mcp` `false` yields a project without `crates/daemon/src/mcp.rs`, whose `crates/daemon/src/main.rs` contains no `.mcp(` call, in which `just lint` and `just test` exit 0.
- [ ] `template/cargo-generate.toml` contains a conditional `ignore` entry for `crates/daemon/src/mcp.rs` keyed on `mcp`.

### Dependencies

**Related:**

- REQ-RUN-0301
- REQ-RUN-0303
- REQ-RUN-0401

### Related Documents

Records in `docs/requirements.md` that this record refers to: REQ-RUN-0304.
