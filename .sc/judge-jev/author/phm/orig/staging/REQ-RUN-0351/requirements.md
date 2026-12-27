# Requirement: MCP flags a failure envelope as an error result

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## REQ-RUN-0351: MCP flags a failure envelope as an error result

**Status:** Active  

### Requirement Statement

This is a property of a project generated from `template/`. Split from REQ-RUN-0203 item 5 on 2026-12-19. Amended 2026-12-27 (owner, phase-m, ANC-003): the failure envelope's `error` is the sc-error/1 document, in place of the `OpError` wire form.

**MUST statements:**

- In a generated project, the `CallToolResult` of an operation tool MUST be flagged as an error result when the `ok` of its envelope is `false`.

### Rationale

MCP hosts that look only at the error flag of a tool result still see the failure, while agents that read the envelope get the sc-error/1 document. REQ-CMD-0005 provides the conversion that sets the flag.

### Success Criteria

**Acceptance Criteria:**

- [ ] The REQ-RUN-0203 test's MCP call for a widget that does not exist returns a `CallToolResult` flagged as an error, and its call for an existing widget returns one not flagged as an error.

### Dependencies

**Requires:**

- REQ-CMD-0005

**Related:**

- REQ-RUN-0203
