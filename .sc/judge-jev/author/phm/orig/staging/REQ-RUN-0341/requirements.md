# Requirement: One constant per operation names its HTTP path, MCP tool and CLI command

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0341: One constant per operation names its HTTP path, MCP tool and CLI command

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- Each operation's HTTP path MUST be derived from the operation's one name constant in `api-types`.
- Each operation's MCP tool name MUST be derived from the operation's one name constant in `api-types`.
- Each operation's CLI command words MUST be derived from the operation's one name constant in `api-types`.

### Rationale

Issue #433: the three names are written by hand in three crates and can drift apart. One constant also lets docs link the three surfaces exactly.

### Success Criteria

**Acceptance Criteria:**

- [ ] Renaming one constant changes the path, the tool name and the command words in one build.
- [ ] No string literal naming an operation remains in `crates/daemon/src` or `crates/cli/src`.

### Related Documents

REQ-RUN-0201 in `docs/requirements.md` defines the three surfaces of an operation.

**External References:**

- [ANC-029 (#433)](../../plans/phase-j/anchors.md#anc-029)
