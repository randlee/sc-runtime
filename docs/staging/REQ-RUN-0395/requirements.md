## REQ-RUN-0395: Each published crate is published separately in dependency order

**Status:** Proposed
**Version:** 0.8.1
**Created:** 2026-12-23
**Last Updated:** 2026-12-27
**Owner:** pyr

### Requirement Statement

Split from [REQ-RUN-0002](requirements.md) obligation 7 and its Phase B and
phase-l extensions on 2026-12-23 in phase-l (owner ruling pyr,
[ADR-RUN-0034](architecture.md)). It applies to each published runtime crate. Amended 2026-12-27 (owner, phase-m, ANC-006; ruling pyr R2): the published runtime crates are `sc-command`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-script`, `sc-config`, `sc-cron`, `sc-transport`, `sc-runtime` and `sc-runtime-desktop`; before phase-m they were `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron` and `sc-script`.

`sc-script` depends on the workspace crates `sc-command` and `monty-invoke`,
and optionally on the crates.io crate `pyo3` (ADR-RUN-0034).

Amended 2026-12-27 (phase-m, architect decision D73, superseding D57): sc-runtime-db-sqlite is published (crates.io 0.8.0; the template depends on it). Version 0.4.0 also removes a duplicate header block. Amended 2026-12-27 (phase-m pass 2): a statement places each published runtime crate after every workspace crate it depends on.

Amended 2026-12-27 (phase-m, architect decision D7, ANC-011): the extension modules `sc-error-http`, `sc-error-cli` and `sc-error-py` (crates.io) and `sc-error-ts` (npm package `@synaptic-canvas/sc-error`, D4) are not in the shared-version release and are not published by this record's commands. Each is published at the sc-error release version, 0.2.1, by its own release, before every package that depends on it, as [REQ-SEH-0006](../../sc-error-http/requirements.md), [REQ-SEC-0004](../../sc-error-cli/requirements.md), [REQ-SEP-0004](../../sc-error-py/requirements.md) and [REQ-SET-0004](../../sc-error-ts/requirements.md) require: `sc-error-http` before `sc-command`, `sc-error-py` before `sc-config-py` and `sc-script`, and `sc-error-ts` before `sc-runtime-ui`. `sc-error-cli` has no dependent among the sc-runtime packages; a generated `cli` crate resolves it from crates.io.

**MUST statements:**

- Each published runtime crate MUST be published to crates.io by its own `cargo publish -p <crate>` command.
- The publish order MUST place `sc-config`, `sc-transport`, `sc-command`, `sc-runtime` and `sc-cron` in that order.
- The publish order MUST place `sc-script` after `sc-command` and `monty-invoke`.
- The publish order MUST place each published runtime crate after every workspace crate it depends on.

### Rationale

Publishing each crate on its own keeps the crates independent deliverables.
crates.io rejects a crate whose dependency is not yet published, so a crate
is published after the workspace crates it depends on. Amended 2026-12-24 (architect ruling, pyr): `sc-script` no longer depends on `sc-storage` or `sc-observability-types` (ADR-RUN-0034, REQ-RUN-0005), so `sc-storage` is removed from its publish order.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension modules take the sc-error release version, 0.2.1 (inside randlee/sc-error they depend on `sc-error` through the workspace in lockstep at 0.2.1, D65; sc-runtime crates keep the `>=0.2.0` floor), and are written and tested in the randlee/sc-error repository.

### Success Criteria

1. The authorized release runs one `cargo publish -p <crate>` per published
   runtime crate.
2. In `release/sc-publish-consumer-input.json`, the `publish_order` of
   `sc-config`, `sc-transport`, `sc-command`, `sc-runtime` and `sc-cron`
   increases in that order.
3. In the same file, the `publish_order` of `sc-script` is greater than that
   of `sc-command` and `monty-invoke`.
4. In the same file, the `publish_order` of each published runtime crate is
   greater than that of every workspace crate it depends on.

Amended 2026-12-27 (phase-m, version 0.7.0, decision D65: in-repo lockstep dependency on `sc-error` 0.2.1).

Amended 2026-12-27 (phase-m, architect decision D78): the sc-error release version is 0.2.2, superseding 0.2.1 above; inside randlee/sc-error the workspace lockstep version is 0.2.2, and sc-runtime crates require `sc-error` `>=0.2.2`.

Amended 2026-12-28 (phase-m, decision D95): the sc-error release version is 0.2.3, superseding 0.2.2 above; inside randlee/sc-error the crates require each other at `=0.2.3`, and sc-runtime crates require `sc-error` `>=0.2.3`.
