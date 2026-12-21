# Requirement: Template CI: crates resolved from the checkout under test

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0369: Template CI: crates resolved from the checkout under test

**Status:** Active  

### Requirement Statement

**MUST statements:**

- In every run of the template CI workflow except the release run, each generated project MUST resolve `sc-config`, `sc-transport`, `sc-command` and `sc-runtime` from the checkout under test.

### Rationale

This makes template CI test the template against the crates at the same commit, so that a pull request changing a crate API and the template together is tested as one change. Keeping the crates and the template in one repository is only useful if CI tests them together at one commit; after the first publish a generated project would otherwise resolve the published crates from crates.io, and a pull request would be tested against the old crate code. REQ-RUN-0003 permits two stand-ins for testing unreleased crate changes, a git tag or a `[patch.crates-io]` entry; a git tag cannot name the commit of an open pull request, which leaves a `[patch.crates-io]` entry with a `path` to each crate directory of the checkout.

### Success Criteria

**Acceptance Criteria:**

- [ ] In a pull-request run, the `Cargo.lock` of each generated project lists the packages `sc-config`, `sc-transport`, `sc-command` and `sc-runtime` with no `source` line (a package resolved from a path has none; one resolved from crates.io has `source = "registry+https://github.com/rust-lang/crates.io-index"`).
- [ ] A pull request that renames a public function in one of the four crates and updates the template's call to it, with no other change, produces a green matrix.

### Implementation Notes

**Key Considerations:**

- OPEN: who writes the `[patch.crates-io]` entries into the generated project (a template option, the driver `scripts/new_project.py`, or this workflow) is not decided; REQ-RUN-0003 owns the question. Writing them after generation must not count as an edit that breaks "green with no edits" (REQ-RUN-0701); how that is reconciled is part of the same question.

### Related Documents

Records not yet imported: REQ-RUN-0003 (docs/requirements.md) and REQ-RUN-0702 (docs/staging/REQ-RUN-0702/requirements.md).

**Requirements:**

- REQ-RUN-0701
