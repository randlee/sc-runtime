# Requirement: CLI backend adapters declare a minimum CLI version and test against recorded transcripts

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2027-01-01
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0041: CLI backend adapters declare a minimum CLI version and test against recorded transcripts

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Each CLI backend adapter MUST declare a minimum supported CLI version and no maximum supported CLI version.
- The automated tests of each CLI backend adapter MUST replay recorded transcripts through a fake child process without live network access or credentials.

### Rationale

ANC-006 (Rand, 2027-01-01): a minimum version with no upper bound lets newer CLI releases run without an adapter release, and replaying recorded transcripts keeps the tests deterministic. This applies to the Claude Code adapter (REQ-AI-0038) and the pi_agent_rust adapter (REQ-AI-0039). One manual live run outside CI is evidence for the adapter, not an obligation of this record.

### Success Criteria

**Acceptance Criteria:**

- [ ] Each CLI backend adapter's source declares a minimum supported CLI version and declares no maximum supported CLI version.
- [ ] With network access disabled and no credentials set, each CLI backend adapter's automated tests pass by replaying recorded transcripts through a fake child process.
