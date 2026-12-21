# Requirement: Template CI: one matrix entry per answers fixture

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0368: Template CI: one matrix entry per answers fixture

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The template CI workflow MUST run each answers fixture as a separate matrix entry labelled with the fixture's file name.
- The template CI workflow MUST derive its list of answers fixtures from the files present in `wizard/fixtures/`.

**MUST NOT statements:**

- Adding an answers fixture MUST NOT require an edit to the template CI workflow.

### Rationale

A separate matrix entry per fixture reports one failing variant by its fixture name. Deriving the list from the directory keeps every fixture tested without a second list to maintain. Phase-j (amended 2026-12-19) adds the `ui` and `mcp_app` answers of REQ-RUN-0334; REQ-RUN-0336 owns the rule that the matrix holds one answers fixture for each combination of them that changes the file set. These rules are decided in this record; they were split from REQ-RUN-0701 on 2026-12-19.

### Success Criteria

**Acceptance Criteria:**

- [ ] A run of the workflow shows one matrix entry per file in `wizard/fixtures/*.json`, each labelled with its fixture name, all green.
- [ ] A pull request that adds a new valid fixture file and changes nothing else produces a run with one more matrix entry.
- [ ] A pull request that breaks the template for `mcp = false` only turns that variant's entry red and leaves `sqlite-mcp` green.

### Related Documents

**Requirements:**

- REQ-RUN-0701
- REQ-RUN-0334
- REQ-RUN-0336
