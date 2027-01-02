# Requirement: Environment-cache work outside hook budget

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0022: Environment-cache work outside hook budget

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- For a time-limited invocation, sc-invoke MUST exclude time spent resolving the directory configuration cache from the hook timeout budget.

### Rationale

Directory configuration resolution precedes the timed hook work; cache lookup or refresh latency does not consume the hook's allotted execution time.

### Success Criteria

With controlled cache-resolution duration and a controlled clock, advancing time during directory configuration resolution leaves the invocation's hook timeout budget unchanged.
