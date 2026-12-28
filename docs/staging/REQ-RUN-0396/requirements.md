## REQ-RUN-0396: The repository and its published crates are MIT licensed

**Status:** Proposed
**Version:** 0.7.1
**Created:** 2026-12-23
**Last Updated:** 2026-12-27
**Owner:** pyr

### Requirement Statement

Split from [REQ-RUN-0002](requirements.md) on 2026-12-23 in phase-l (owner
ruling pyr, [ADR-RUN-0034](architecture.md)). The MIT licence was decided by
the owner on 2026-09-20; phase-l extends it to `sc-script`. It applies to each published runtime crate. Amended 2026-12-27 (owner, phase-m, ANC-006; ruling pyr R2): the published runtime crates are `sc-command`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-script`, `sc-config`, `sc-cron`, `sc-transport`, `sc-runtime` and `sc-runtime-desktop`; before phase-m they were `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron` and `sc-script`. Amended 2026-12-27 (phase-m, architect decision D7, ANC-011): the licence statement also applies to each extension module: `sc-error-http`, `sc-error-cli`, `sc-error-py` and `sc-error-ts` (npm package `@synaptic-canvas/sc-error`). Version 0.3.0 also removes a duplicate header block. Amended 2026-12-27 (phase-m, architect decision D73, superseding D57): sc-runtime-db-sqlite is published (crates.io 0.8.0; the template depends on it).

This says nothing about the licence of a generated project, which is a
generation option ([REQ-RUN-0401](requirements.md)): the generator is also
used for projects that are not MIT licensed and not open source.

Open question: whether each crate directory also ships its own copy of the
licence file is not decided.

**MUST statements:**

- The `license` field of each published runtime crate and of each extension module MUST be `MIT`.
- The repository's `LICENSE` file MUST be the MIT licence text.

### Rationale

The owner decided on 2026-09-20 that this repository and every crate it
publishes are MIT licensed.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension modules take the sc-error release version, 0.2.1 (inside randlee/sc-error they depend on `sc-error` through the workspace in lockstep at 0.2.1, D65; sc-runtime crates keep the `>=0.2.0` floor), and are written and tested in the randlee/sc-error repository.

### Success Criteria

1. Each `crates/<crate>/Cargo.toml` of a published runtime crate resolves
   `license` to `MIT` (directly or through `license.workspace = true`).
2. The repository root `LICENSE` file is the MIT licence text.
3. In the randlee/sc-error repository, the `Cargo.toml` of `crates/sc-error-http`, `crates/sc-error-cli` and
   `crates/sc-error-py`, and the `package.json` of `packages/sc-error-ts`, each
   set `license` to `MIT`.

Amended 2026-12-27 (phase-m, version 0.6.0, decision D65: in-repo lockstep dependency on `sc-error` 0.2.1).

Amended 2026-12-27 (phase-m, architect decision D78): the sc-error release version is 0.2.2, superseding 0.2.1 above; inside randlee/sc-error the workspace lockstep version is 0.2.2, and sc-runtime crates require `sc-error` `>=0.2.2`.

Amended 2026-12-28 (phase-m, decision D95): the sc-error release version is 0.2.3, superseding 0.2.2 above; inside randlee/sc-error the crates require each other at `=0.2.3`, and sc-runtime crates require `sc-error` `>=0.2.3`.
