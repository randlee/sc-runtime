# Requirement: Production release crates link no sc-compose or ATM crate

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## REQ-RUN-0382: Production release crates link no sc-compose or ATM crate

**Status:** Active  

### Requirement Statement

Split from [REQ-RUN-0005](../../requirements.md) on 2026-12-19 (phase-j, run-phase-j.56).

Amended 2026-12-27 (phase-m, architect decision D19): `sc-error` and the `sc-error-*` extension modules are runtime dependencies, not tool packages, so this rule permits them.

A production release crate is one of `sc-config`, `sc-transport`, `sc-command`, `sc-runtime` and `sc-cron`. The sc-compose and ATM crates are the tool crates. Package identity, rather than dependency-key spelling, governs this rule: known tool packages include `sc-compose`, `sc-compose-*`, `agent-team-mail`, `agent-team-mail-core`, and `atm-*`; imports include the corresponding Rust library names such as `sc_compose` and `atm_core`. The rule applies to every supported production feature combination and to normal/build dependency edges. Dev-only test and benchmark references are permitted. Invoking either external CLI through an application-configured host adapter remains permitted and does not link its Rust crate. Boundary lint rejects production edges/imports; companion production cargo-tree checks cover renamed or transitive external packages that the workspace-only boundary tool cannot inspect.

**MUST statements:**

- Every production release crate MUST exclude every known tool package from its dependencies, identified by package identity.
- Every production release crate MUST exclude every tool library name from its Rust imports.

### Rationale

Renaming a dependency must not bypass the production exclusion, so the check follows the package identity, not the key a manifest spells.

### Success Criteria

**Acceptance Criteria:**

- [ ] Test fixtures add each known tool package, and a renamed equivalent, as a production dependency or import of a production release crate; boundary lint or the companion production cargo-tree check rejects each one, instead of relying only on an `atm` prefix match.

### Dependencies

**Related:**

- REQ-RUN-0005
