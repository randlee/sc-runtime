# Requirement: Environment merge precedence

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0018: Environment merge precedence

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-invoke MUST merge environment entries in this order, with later layers taking precedence: cached dotenv or config entries for the job cwd; daemon environment entries whose names are explicitly selected by env_passthrough; the job's saved map; caller Env.
- For environment names that differ only in case across layers, sc-invoke MUST retain the higher-precedence layer's entry with its original name casing.
- The environment-merge test suite MUST verify on Windows that a case-only name clash retains the higher-precedence entry's value and original name casing.

### Rationale

D3 and D4.3 establish environment precedence; D4.14 preserves name casing and requires Windows coverage for case-only clashes.

### Success Criteria

- Controlled maps place the same name in each layer and demonstrate the stated winner at every adjacent precedence boundary.
- Controlled maps with names differing only in case demonstrate retention of the winning name and value, including execution of the case-clash check on Windows.
