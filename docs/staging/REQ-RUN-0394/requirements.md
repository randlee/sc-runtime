## REQ-RUN-0394: Published crates carry their own packaging metadata

**Status:** Proposed
**Version:** 0.6.1
**Created:** 2026-12-23
**Last Updated:** 2026-12-27
**Owner:** pyr

### Requirement Statement

Split from [REQ-RUN-0002](requirements.md) obligations 4, 5 and 6 on
2026-12-23 in phase-l (owner ruling pyr, [ADR-RUN-0034](architecture.md)).
It applies to each published runtime crate. Amended 2026-12-27 (owner, phase-m, ANC-006; ruling pyr R2): the published runtime crates are `sc-command`, `sc-storage`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-script`, `sc-config`, `sc-cron`, `sc-transport`, `sc-runtime` and `sc-runtime-desktop`, each under `crates/<crate>/`; before phase-m they were `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-cron` and `sc-script`. Amended 2026-12-27 (phase-m, architect decision D7, ANC-011): the metadata statement also applies to each extension module published on crates.io (`sc-error-http`, `sc-error-cli` and `sc-error-py`), each in its own self-contained crate folder `crates/<module>/` of the randlee/sc-error repository (D60). Version 0.3.0 also removes a duplicate header block. Amended 2026-12-27 (phase-m, architect decision D18): `sc-runtime-db-sqlite` stays unpublished ([REQ-RUN-0706](../REQ-RUN-0706/requirements.md)), so it is removed from the published runtime crates, and criterion 4 adds a package listing for each crate published for the first time in phase-m.

The README example uses that crate alone; for `sc-runtime` it may use the
other three, since `sc-runtime` assembles them. The sc-runtime design requires
only that each crate has its own README; that the README holds an example, and
that the example is compiled as a doctest, is decided in this document. The
crate versions are independent and need not be equal. The crates.io metadata fields are `name`, `version`, `description`,
`license`, `repository` and `readme`; this six-field list is decided in this
document; the design says only "crates.io metadata".

Open question: the minimum cargo version this repository requires is not decided.
Success criterion 4 needs a cargo whose `cargo publish` accepts `--workspace`.

**MUST statements:**

- Each published runtime crate MUST have its own `crates/<crate>/README.md` containing a usage example that compiles as a doctest of that crate.
- Each published runtime crate MUST have its own `version` in its `Cargo.toml` `[package]` table.
- The `[package]` table of each published runtime crate and of each extension module published on crates.io MUST set every crates.io metadata field.

### Rationale

The six fields make each crate publishable to crates.io as it stands, and an
independent version lets one crate release without the others. A README
example compiled as a doctest documents the crate and cannot rot.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension modules take the sc-error release version, 0.2.1 (inside randlee/sc-error they depend on `sc-error` through the workspace in lockstep at 0.2.1, D65; sc-runtime crates keep the `>=0.2.0` floor), and are written and tested in the randlee/sc-error repository.

### Success Criteria

1. Each `crates/<crate>/README.md` exists and contains a Rust code block
   showing use of that crate; the code block is compiled as a doctest (for
   example through `#![doc = include_str!("../README.md")]`) and
   `cargo test -p <crate> --doc` exits 0.
2. Each `crates/<crate>/Cargo.toml` `[package]` table has a `version` key.
3. Each `crates/<crate>/Cargo.toml`, and the `Cargo.toml` of `crates/sc-error-http`,
   `crates/sc-error-cli` and `crates/sc-error-py`, sets the six `[package]`
   fields, and none of them is inherited from a value that would be wrong for
   that crate.
4. For each of `sc-config`, `sc-transport` and `sc-command`,
   `cargo publish --dry-run -p <crate>` exits 0 and prints no warning about
   missing manifest metadata. `sc-runtime` depends on those three, and a
   per-crate dry run resolves them from crates.io, where they do not exist
   before the first publish. So until all three are on crates.io,
   `sc-runtime` is checked with `cargo publish --dry-run --workspace`
   (exits 0, no metadata warning); after that, with
   `cargo publish --dry-run -p sc-runtime`. This split is decided in this
   document. For `sc-cron`, `sc-script`, `sc-storage`, `sc-runtime-db-sqlx`,
   `sc-invoke`, `monty-invoke` and `sc-runtime-desktop`,
   `cargo package --list -p <crate>` exits 0.

Amended 2026-12-27 (phase-m, version 0.6.0, decision D65: in-repo lockstep dependency on `sc-error` 0.2.1).

Amended 2026-12-27 (phase-m, architect decision D78): the sc-error release version is 0.2.2, superseding 0.2.1 above; inside randlee/sc-error the workspace lockstep version is 0.2.2, and sc-runtime crates require `sc-error` `>=0.2.2`.

Amended 2026-12-28 (phase-m, decision D95): the sc-error release version is 0.2.3, superseding 0.2.2 above; inside randlee/sc-error the crates require each other at `=0.2.3`, and sc-runtime crates require `sc-error` `>=0.2.3`.
