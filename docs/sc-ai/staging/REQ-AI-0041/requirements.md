# Requirement: CLI backend adapters declare a minimum CLI version and test against recorded transcripts

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2027-01-01
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0041: CLI backend adapters declare a minimum CLI version and test against recorded transcripts

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Each CLI backend adapter MUST declare a minimum supported CLI version.
- The automated tests of each CLI backend adapter MUST replay recorded transcripts through a fake child process without live network access or credentials.
- When the detected CLI version is below the adapter's declared minimum supported CLI version, or is missing or unparseable, each CLI backend adapter MUST fail with an sc-error/1 document whose code is `AI.BACKEND_VERSION_UNSUPPORTED`, whose hint is `install <backend> >= <minimum>`, and whose fields are `backend`, `minimum` and `found`, with `found` set to `unknown` when the version is missing or unparseable.

**MUST NOT statements:**

- A CLI backend adapter MUST NOT declare a maximum supported CLI version.

### Rationale

ANC-006 (Rand, 2027-01-01): a minimum version with no upper bound lets newer CLI releases run without an adapter release, and replaying recorded transcripts keeps the tests deterministic. This applies to the Claude Code adapter (REQ-AI-0038) and the pi_agent_rust adapter (REQ-AI-0039). One manual live run outside CI is evidence for the adapter, not an obligation of this record.

Amendment 0.2.0 (2027-01-01): adds the version error contract of phase-o decision D45 (owner-approved): a CLI version below the declared minimum, or a missing or unparseable version, fails with `AI.BACKEND_VERSION_UNSUPPORTED` so the UI can show the install hint. The Claude adapter checks the init version, the pi adapter parses `pi --version`, and the Codex adapter checks the initialize userAgent.

### Success Criteria

**Acceptance Criteria:**

- [ ] Each CLI backend adapter's source declares a minimum supported CLI version and declares no maximum supported CLI version.
- [ ] With network access disabled and no credentials set, each CLI backend adapter's automated tests pass by replaying recorded transcripts through a fake child process.
- [ ] A recorded transcript whose CLI version is below the adapter's declared minimum makes the adapter return an sc-error/1 document with code `AI.BACKEND_VERSION_UNSUPPORTED`, hint `install <backend> >= <minimum>`, and fields `backend`, `minimum` and `found` set to the detected version.
- [ ] A recorded transcript with a missing or unparseable CLI version makes the adapter return the same code and hint with `found` set to `unknown`.
