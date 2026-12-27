## NFR-RUN-0001: A CLI never links server-side dependencies

**Status:** Active  
**Version:** 0.1.1  
**Last Updated:** 2026-12-27  

### Requirement Statement

This item is the single owner of the rule that a command-line client does not
depend on the daemon's stack. Other items that touch the rule reference this
one and use its criteria.

A command-line client built on these crates MUST NOT have `axum`, `rmcp` or
`sqlx` anywhere in its normal dependency graph, directly or transitively.
"Normal" means the edges `cargo tree -e normal` follows: dev-dependencies and
build-dependencies are outside the rule, so a test inside the `cli` crate may
use server-side crates. The rule applies to the `cli` crate of every
generated project (`crates/cli` in the generated workspace).

The rule is defined for a CLI built as its own cargo selection:
`cargo build -p <cli package>`. In that build cargo resolves features for
the CLI's own dependency graph only.

To make that possible:

- `sc-transport` and `sc-command` MUST keep their server-side dependencies
  (`axum` for both, and also `rmcp` for `sc-command`) behind a cargo feature
  named `server`, and `server` MUST be off by default. The feature name comes
  from the sc-runtime design; that it is off by default is decided in this
  document. For `sc-transport`, the `server` gating is owned by
  [NFR-TRN-0007](sc-transport/requirements.md), its tests with and without `server`
  by [NFR-TRN-0008](sc-transport/requirements.md), and its allowed third-party
  dependencies by [NFR-TRN-0001](sc-transport/requirements.md). For `sc-command`,
  all three are owned by [NFR-CMD-0001](sc-command/requirements.md).
  Amended 2026-12-27 (phase-m pass 3, D25).
- The generated `cli` crate MUST depend only on `api-types`, `sc-transport`,
  `sc-command` and `sc-config` among workspace and sc-runtime crates. It MUST
  NOT enable the `server` feature of `sc-transport` or `sc-command`.
- The generated `cli` crate MUST NOT have a normal dependency on the
  `sc-runtime` crate, the `service` crate, the `daemon` crate or any
  `store-*` crate.

Sprint a-1 measured both selections and closed this question. The normative
selection is `cargo build -p <project>-cli`. v0.1 rendered that package as
`cli`, and a-6 measured `cargo tree -p cli -e normal` on that package. Sprint
`b-8` renders the package as `<project>-cli` and the daemon package as
`<project>-daemon` ([REQ-RUN-0329](requirements.md)). Amended 2026-10-25. A
workspace-wide build is exempt: under `cargo build --workspace` the CLI graph
may contain `axum`, `rmcp`, and `sqlx` because cargo unifies the `server`
feature. Splitting `sc-transport` and `sc-command` into client and server
crates is rejected for v0.1. a-5 does not run that command. The measurement
is the sprint a-1 evidence record in `docs/architecture.md`.  
Open question: the recipe or command by which a generated project builds and
releases its `cli` binary (so that it is built with `-p`) is not decided. The
public recipes of the sc-lint 0.8.4 install do not include a build recipe.

### Rationale

The CLI is a thin HTTP client of the daemon. Linking the daemon's stack would
multiply its build time and binary size. Having `sqlx` available in the CLI
would also make a direct-database shortcut possible, and the daemon must stay
the only process that opens the local database.

### Success Criteria

`<cli package>` is the package name of the generated `crates/cli`.

1. In a project generated from every file in `wizard/fixtures/*.json`,
   `cargo tree -p <cli package> -e normal --prefix none` prints no line
   beginning with `axum ` (the name, then a space), none beginning with
   `rmcp `, none beginning with `sqlx `, and none beginning with
   `sc-runtime `. The resolved tree is the evidence; a manifest that merely
   looks right is not.
2. In the same projects, `cargo build -p <cli package> --release` exits 0,
   and `cargo tree -p <cli package> -e normal --prefix none -f '{p} {f}'`
   prints the lines for `sc-transport` and `sc-command` with no `server` in
   their feature lists.
3. The generated `crates/cli/Cargo.toml` names `sc-transport` and
   `sc-command` without `features = ["server"]`, and names none of
   `sc-runtime`, `service`, `daemon`, `store-sqlite`, `store-postgres` under
   `[dependencies]`.
4. The default-feature trees of `sc-transport` and `sc-command` in this
   repository are checked by the criteria of NFR-TRN-0008 and NFR-CMD-0001,
   in the same `cargo tree` form as criterion 1; they are not repeated here.
5. Workspace-wide builds are exempt, as stated in the Requirement Statement.
   No criterion inspects the `cli` binary produced by `cargo build --workspace`.
   a-6 owns `cargo tree -p <cli package> -e normal`. a-5 does not run it.


Selected `cron_commands` consumers may depend on defaults-only
sc-cron-commands DTOs directly or through api-types. That edge must introduce
no scheduler, SQLite, Tokio, Monty or server dependency; isolated CLI graph
proofs and all other forbidden edges remain binding. `cron_commands=false`
is the generation default; true requires cron and preserves independently
disabled MCP. Schema activation belongs only on selected daemon/service
projection edges, never shared CLI defaults.

---
