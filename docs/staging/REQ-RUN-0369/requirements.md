# Requirement: Template CI: crates resolved from the checkout under test

**Status:** Active  
**Version:** 1.4.0
**Created:** 2026-12-19  
**Last Updated:** 2026-12-27
**Owner:** Rand Lee  

---

## REQ-RUN-0369: Template CI: crates resolved from the checkout under test

**Status:** Active  

### Requirement Statement

Amended 2026-12-27 (phase-m pass 5, architect decision D42): statement 1 states the general rule. Every crate in this repository that a generated project depends on directly resolves from the checkout under test, including `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx` when its store renders, `sc-cron` when the project enables `cron`, and `sc-error-cli`.

Amended 2026-12-27 (phase-m pass 2): criterion 3 names the crates of statement 1, which are now five, in place of "the four crates".

Amended 2026-12-27 (phase-m, ANC-010, REQ-RUN-0709): each generated project also resolves the extension module `sc-error-cli`, which its `cli` crate depends on, from the checkout under test.

Amended 2026-12-23 in phase-l (architect ruling, pass 2): a generated project with `script_endpoints` `true` also resolves `sc-script` and the workspace crates it depends on from the checkout under test.

**MUST statements:**

- In every run of the template CI workflow except the release run, each generated project MUST resolve every crate in this repository that it depends on directly from the checkout under test.
- In every run of the template CI workflow except the release run, each generated project whose `script_endpoints` answer is `true` MUST resolve `sc-script`, `monty-invoke` and `sc-command` from the checkout under test.

### Rationale

This makes template CI test the template against the crates at the same commit, so that a pull request changing a crate API and the template together is tested as one change. Keeping the crates and the template in one repository is only useful if CI tests them together at one commit; after the first publish a generated project would otherwise resolve the published crates from crates.io, and a pull request would be tested against the old crate code. REQ-RUN-0003 permits two stand-ins for testing unreleased crate changes, a git tag or a `[patch.crates-io]` entry; a git tag cannot name the commit of an open pull request, which leaves a `[patch.crates-io]` entry with a `path` to each crate directory of the checkout.

The phase-l amendment adds `sc-script`, which a generated project with `script_endpoints` `true` depends on (ADR-RUN-0034), and the workspace crates `sc-script` depends on in the crate graph of `docs/architecture.md`: `sc-command` and `monty-invoke`. Amended 2026-12-24 (architect ruling pyr, plan gate run-phase-l.32): `sc-script` no longer depends on `sc-storage` (ADR-RUN-0034), so `sc-storage` is dropped from this list. Amended 2026-12-27 (phase-m pass 5, D42): statement 1 now covers every direct dependency, so `sc-storage`, the database adapter crates and `sc-cron` resolve from the checkout whenever a generated project depends on them directly. Crates those depend on inside this repository, workspace members and extension modules alike, resolve from the same checkout through their own path entries.

### Success Criteria

**Acceptance Criteria:**

- [ ] In a pull-request run, the `Cargo.lock` of each generated project lists every crate in this repository that the project depends on directly with no `source` line; for every project this includes `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-storage` and `sc-error-cli`, plus `sc-runtime-db-sqlite` or `sc-runtime-db-sqlx` when the store that depends on it renders and `sc-cron` when the project enables `cron` (a package resolved from a path has none; one resolved from crates.io has `source = "registry+https://github.com/rust-lang/crates.io-index"`).
- [ ] In a pull-request run, the `Cargo.lock` of each generated project whose `script_endpoints` answer is `true` lists the packages `sc-script`, `monty-invoke` and `sc-command` with no `source` line. Added 2026-12-23 (phase-l); amended 2026-12-24.
- [ ] A pull request that renames a public function in one of the crates of statement 1 and updates the template's call to it, with no other change, produces a green matrix.

### Implementation Notes

**Key Considerations:**

- OPEN: who writes the `[patch.crates-io]` entries into the generated project (a template option, the driver `scripts/new_project.py`, or this workflow) is not decided; REQ-RUN-0003 owns the question. Writing them after generation must not count as an edit that breaks "green with no edits" (REQ-RUN-0701); how that is reconciled is part of the same question.

### Related Documents

Records not yet imported: REQ-RUN-0003 (docs/requirements.md) and REQ-RUN-0702 (docs/staging/REQ-RUN-0702/requirements.md).

**Requirements:**

- REQ-RUN-0701
- REQ-RUN-0366
