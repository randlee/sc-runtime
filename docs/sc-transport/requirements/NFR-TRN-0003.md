# Non-Functional Requirement: `sc-transport` depends on no other workspace crate

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## NFR-TRN-0003: `sc-transport` depends on no other workspace crate

**Status:** Active  

### Requirement Statement

The forbidden-crate table:

| Forbidden crate | What it is |
|---|---|
| `sc-config` | library crate of this workspace |
| `sc-command` | library crate of this workspace |
| `sc-runtime` | library crate of this workspace |
| `sc-runtime-db-sqlite` | rusqlite write actor |
| `sc-cron` | SQLite-backed cron |
| `sc-observability` | the SC logging and telemetry crate |
| `sc-observability-otlp` | its OpenTelemetry export crate |
| `sc-observability-types` | its error-code crate |

The list is owned by [REQ-RUN-0005](../../requirements.md), which states the
workspace-internal and forbidden edges of all four crates; this item applies
it to `sc-transport`.

The crate's boundary manifest under the repository directory
`boundaries/sc-transport/` is a TOML file. Sprint a-3 lints it as a
single-crate workspace (`sc-lint lint sc-boundary --root crates/sc-transport`).
sc-lint 0.8.0 lists a `forbidden_edges` target only when that target is a
workspace member of the lint tree, and it exits 3 for a name absent from
the workspace and from the cargo resolve
([REQ-RUN-0005](../../requirements.md)). The root workspace includes
`sc-runtime-db-sqlite`, so `boundaries/sc-transport/sc-transport.toml` lists
`sc-transport -> sc-runtime-db-sqlite`. Other workspace-member edges from the
table above are listed when those targets are members of the lint tree.
`sc-cron` is not a member during sprint `b-1`, so it is not a
`forbidden_edges` entry yet. Crates.io names stay on the `cargo tree` check:
no line begins with `sc-config `, `sc-command `, `sc-runtime `,
`sc-runtime-db-sqlite `, `sc-cron `, `sc-observability `,
`sc-observability-types `, or `sc-observability-otlp ` (each name followed
by a space).

`allowed_dependents` is `sc-runtime`. a-5 added that name once the
four-crate workspace existed. Naming it before it was a workspace member
would make sc-lint 0.8.0 exit 3.

`allowed_dependencies` for the default build is `tokio`, `reqwest`, `serde`,
and `serde_json`. `axum` is absent from that list because the manifest has no
feature key; [NFR-TRN-0001](NFR-TRN-0001.md) checks it with `cargo tree`.
`sc-lint-boundary` checks inter-crate edges and the public facade list only.

**MUST statements:**

- The forbidden-crate list of this item MUST stay identical to the list
  owned by [REQ-RUN-0005](../../requirements.md).

**MUST NOT statements:**

- `crates/sc-transport/Cargo.toml` MUST NOT list any of the crates in the
  forbidden-crate table under `[dependencies]`, `[dev-dependencies]`,
  `[build-dependencies]` or any target-specific dependency table, with any
  feature set.

### Rationale

Each of the four crates must build and test on its own and be usable without
the other three or the template ([REQ-RUN-0002](../../requirements.md)), so any
of them can be used by programs that are not sc-runtime daemons or move to
its own repository later. The three standalone crates `sc-config`,
`sc-transport` and `sc-command` have no dependency edges among them; only
`sc-runtime` knows the others ([ADR-RUN-0003](../../architecture.md)).
`sc-observability` is forbidden because observability is not wrapped: a
project's `main.rs` initialises it directly and no library crate of this
workspace depends on it ([ADR-RUN-0004](../../architecture.md)).

### Success Criteria

1. `cargo tree -p sc-transport -e normal --prefix none` and the same command
   with `--features server` each print no line beginning with `sc-config `,
   `sc-command `, `sc-runtime `, `sc-runtime-db-sqlite `, `sc-cron `,
   `sc-observability `, `sc-observability-types `, or
   `sc-observability-otlp ` (each name followed by a space).
2. Inspection of `crates/sc-transport/Cargo.toml` finds none of those names
   as a key in `[dependencies]`, `[dev-dependencies]`,
   `[build-dependencies]`, or a `[target.*]` dependency table.
3. A TOML manifest file exists under `boundaries/sc-transport/`. Its
   `forbidden_edges` list records the workspace-member edges
   [REQ-RUN-0005](../../requirements.md) requires for `sc-transport` that are
   members of the lint tree, including `sc-transport -> sc-runtime-db-sqlite`.
   `sc-cron` is omitted until it is a workspace member, because sc-lint 0.8.0
   exits 3 for a target absent from the workspace. Its `allowed_dependents`
   list is `sc-runtime`. Its `allowed_dependencies` are `tokio`, `reqwest`,
   `serde`, and `serde_json`.
4. `sc-lint lint sc-boundary --root crates/sc-transport` exits 0. Root
   `just lint` across all four manifests stays with a-5.
5. `cargo test -p sc-transport` passes from a clean checkout.
