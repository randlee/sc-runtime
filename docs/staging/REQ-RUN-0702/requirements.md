## REQ-RUN-0702: Release `v0.1.0`: crates published, repository tagged

**Status:** Active  
**Version:** 2.3.1
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27
**Owner:** Rand Lee  

### Requirement Statement

The release `v0.1.0` of the repository `randlee/sc-runtime` is complete only
when the statements below, [REQ-RUN-0704](../REQ-RUN-0704/requirements.md) and [REQ-RUN-0705](../REQ-RUN-0705/requirements.md) all hold. Split on 2026-12-20 (decision run-phase-j.275, at most four MUST statements per record): the template manifests at the tag are [REQ-RUN-0704](../REQ-RUN-0704/requirements.md), the fixture matrix and `examples/spike` at the tag are [REQ-RUN-0705](../REQ-RUN-0705/requirements.md), and the `0.1.1` initial release is [REQ-RUN-0706](../REQ-RUN-0706/requirements.md).

The version number of each published crate is not constrained by this
requirement; each crate carries its own version. `sc-runtime` depends on the
other three crates. The `v0.1.0` crate set is `sc-config`, `sc-transport`, `sc-command` and `sc-runtime`.

**MUST statements:**

- Every crate of the `v0.1.0` crate set MUST be published to crates.io.
- `sc-runtime` MUST be published after `sc-config`, `sc-transport` and `sc-command`.
- The commit that satisfies [REQ-RUN-0704](../REQ-RUN-0704/requirements.md) and [REQ-RUN-0705](../REQ-RUN-0705/requirements.md) MUST carry the git tag `v0.1.0`.

### Rationale

A generated project must depend on the four crates by crates.io version
([REQ-RUN-0003](requirements.md)), because a path dependency copied into each
project can never be upgraded. Until the crates are published that rule can
only be met through a patch entry or a git tag standing in. The release is
the point at which generated projects become upgradeable by a normal
`cargo update`.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension modules take the sc-error release version, 0.2.1 (inside randlee/sc-error they depend on `sc-error` through the workspace in lockstep at 0.2.1, D65; sc-runtime crates keep the `>=0.2.0` floor), and are written and tested in the randlee/sc-error repository.

### Success Criteria

1. `cargo info sc-config`, `cargo info sc-transport`, `cargo info sc-command`
   and `cargo info sc-runtime` each report a version published on crates.io.
2. `git tag -l v0.1.0` prints `v0.1.0`.

Phase C authorized 0.2.0 continuation

The owner clarified on 2026-11-04: "I expect we will release all crates every
release". C-4 is the sole authorized release handoff for every public crate of the
[REQ-RUN-0001](../REQ-RUN-0001/requirements.md) member table at the shared 0.2.0 version, which then were: sc-config, sc-transport, sc-command, sc-runtime,
sc-cron and sc-cron-commands. The internal publish=false SQLite helper stays
private. Publish in dependency order, including command before cron/runtime
and cron before adapter, after each prerequisite's exact registry visibility.
The tag v0.2.0 identifies that shared-version release only after the existing
human authorization and real consumer-proof conditions hold.

Amended 2026-12-27 (phase-m, architect decision D7, ANC-011): the sc-error
extension modules `sc-error-http`, `sc-error-cli` and `sc-error-py` (crates.io)
and `sc-error-ts` (npm package `@synaptic-canvas/sc-error`) are not members of the
[REQ-RUN-0001](../REQ-RUN-0001/requirements.md) member table and are not in
the shared-version release. Each is published at the sc-error release version,
0.2.3 (decision D95), by its own release,
before every sc-runtime crate that depends on it; `sc-error-ts` is published
before `sc-runtime-ui`. REQ-SEH-0006, REQ-SEC-0004, REQ-SEP-0004 and
REQ-SET-0004 own that order.

C-3 owns coherent normal manifests/lock/template and canonical kit-input
regeneration; C-4 qualifies the existing pinned kit's all-crates version
checks, ordered publication and exact registry visibility. It then runs the
no-patch registry fixture. Checkout-patched tests cannot establish registry
acceptance. ADR-RUN-0203 retains the frozen third-party package/schema matrix
and rusqlite0.39/libsqlite3-sys0.37 constraint. Historical selective-probe
failure is not a current capability prerequisite; do not claim it passed or
add an unnecessary selective publisher enhancement. No hand-edited vendored
workflow bypass or publication authority follows from these declarations.

### Related Documents

- [REQ-RUN-0704](../REQ-RUN-0704/requirements.md), [REQ-RUN-0705](../REQ-RUN-0705/requirements.md), [REQ-RUN-0706](../REQ-RUN-0706/requirements.md): split from this record.
- [ADR-RUN-0031](../../architecture.md): generated manifests name the crates by version.

---

Amended 2026-12-27 (phase-m, version 2.3.0, decision D65: in-repo lockstep dependency on `sc-error` 0.2.1).

Amended 2026-12-27 (phase-m, architect decision D78): the sc-error release version is 0.2.2, superseding 0.2.1 above; inside randlee/sc-error the workspace lockstep version is 0.2.2, and sc-runtime crates require `sc-error` `>=0.2.2`.

Amended 2026-12-28 (phase-m, decision D95): the sc-error release version is 0.2.3, superseding 0.2.2 above; inside randlee/sc-error the crates require each other at `=0.2.3`, and sc-runtime crates require `sc-error` `>=0.2.3`.
