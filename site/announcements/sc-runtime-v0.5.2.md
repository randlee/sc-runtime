# sc-runtime v0.5.2 — Consistent Snapshot Reads, and a Release Train That Measures Itself

**Released:** December 9, 2026 · **Tag:** `v0.5.2` · **Supersedes:** `v0.5.1` (December 9, 2026) · **Previous minor:** `v0.5.0` (December 8, 2026)

[Changelog](https://github.com/randlee/sc-runtime/blob/main/CHANGELOG.md) · [Release notes](https://github.com/randlee/sc-runtime/releases/tag/v0.5.2)

This note covers **both** patches: `v0.5.1` shipped earlier the same day and had no announcement of its own. Both are published and none are yanked — **install 0.5.2**; `v0.5.1`'s release preflight could not see `sc-compose`, so its benchmark evidence was not produced through the real composition script.

```toml
sc-runtime             = "0.5.2"
sc-config              = "0.5.2"
sc-transport           = "0.5.2"
sc-command             = "0.5.2"
sc-record-attr         = "0.5.2"
sc-storage             = "0.5.2"
sc-runtime-db-sqlite   = "0.5.2"
sc-runtime-db-sqlx     = "0.5.2"
sc-invoke              = "0.5.2"
monty-invoke           = "0.5.2"
sc-cron                = "0.5.2"
```

All eleven published crates share one version, and the workspace version is now the single source for the crates *and* for the runtime dependency a generated project declares. No public API is removed in 0.5.1 or 0.5.2 — this release is additive.

---

## Rust Product Developer — every multi-statement read sees one view, and never queues behind a writer

**As a Rust product developer, I want a batteries-included runtime for CLI, MCP, SQL/SQLite, daemon and web-server plug-ins, so that I don't re-implement tokio setup, storage, shutdown and retry in every SC tool.**

`sc-runtime-db-sqlite` gains a public snapshot read: `SharedDb::read_snapshot(deadline, work)` and its async form `read_snapshot_async`. The closure runs on one pooled reader connection inside `BEGIN DEFERRED … COMMIT`, so all of its statements observe the database as of the first one — a count followed by a page, a parent row followed by its children, a report that reads four tables, all consistent without you staging a transaction yourself. Under WAL, readers do not wait on the writer, so the snapshot costs you no writer queueing; the first statement pins the view and writer commits made afterwards stay invisible for the rest of the closure.

The safety boundary is enforced rather than documented. Any statement SQLite reports as a write is refused, and an authorizer refuses `BEGIN`, `COMMIT`, `ROLLBACK`, savepoints, `ATTACH`, `DETACH`, pragmas that take an argument (including reads such as `table_info(x)`) and `pragma_*()` table functions, reporting `STO.INVALID`. The closure cannot end the transaction or mutate the pooled reader's state, and it holds one reader slot for its whole duration — `deadline` bounds both waiting for a reader and running on it. Ordinary SQLite syntax is not restricted: `INDEXED BY`, `unixepoch()`, `EXISTS` and `UNION ALL` all work.

One import trap, deliberate and documented on the method: the closure parameter is the **sync** `SqlReader`, imported from `sc_runtime_db_sqlite::sync`, not the async trait of the same name at the crate root. `read_snapshot_async` requires both the `async` and `sync` features, because the closure is synchronous by design — it runs on the reader-pool thread.

The rest of 0.5.1/0.5.2 for this persona is upgrade hygiene: `rmcp` macro version skew inside the template is fixed, the workspace version is single-sourced so crate and generated-project dependency versions cannot drift apart, and the version-only-bump false positive that tripped the benchmark gate is gone.

---

## Plugin Author — the adapter grows a query surface, nothing else changes under you

**As a plugin author, I want stable, separately-published leaf contracts, so that I can depend on the transport or config layer without dragging the whole runtime into my crate.**

The snapshot read lives in `sc-runtime-db-sqlite`, the adapter crate you already depend on for a SQLite store — no new crate appears in the graph, no leaf contract changes, and the `Reader`/`Writer`/`Tx`/`Transactional` surface from 0.5.0 is untouched. If your plug-in reads several rows that must agree with each other, this replaces hand-rolled transaction plumbing with one call; if it does not, nothing about your crate needs to move to 0.5.2 beyond the version bump.

---

## Template / CI Integrator — generated projects read their own contract, and `cron` now implies a database

**As a team lead starting a new SC tool, I want a generated project skeleton that is already lint-clean and just-ready, so that "new repo" does not mean "new drift".**

Generation now reads the `sc-runtime` architecture contract from the generated project's own tree only, instead of reaching into an ambient checkout — a generated project is self-describing, and a contract edit in the template reaches the project it produced rather than some other one on the same machine. The `cron` answer is the fifth generation option and the schema states its conditional requirement with `if`/`then`: answering `cron: true` requires a database, so the generator fails at validation instead of emitting a daemon whose scheduler has nowhere to store its schedules.

Version drift is closed at the release level. The workspace version is the single source for crate versions and for the `sc-runtime` dependency the template declares into a generated project, the SQLite and hook benchmark locks sync to it, and a version-only bump no longer trips the benchmark gate — so a release commit measures the same numbers as the release it ships.

The measurement side got the same treatment. Template code is not measured by the benchmark gate, `just` is extracted with Python because the arm64 Windows image has no `unzip`, and the crates job is pinned to `ubuntu-24.04` for its LLVM. In 0.5.2 the release preflight provides `sc-compose` to the benchmark gate and the gate is expected to run through `with_sc_compose.sh`, the controlled 0.5.2 campaign is recorded, the benchmark-pass tag is `benchmark-v0.5.2`, and `sccache` is wired into every rust-build-cache job. `xwin-clippy` and the advisory checks moved to nightly.

---

## Skipped in this release

- **Observability Consumer** — no logging or OTLP change in 0.5.1 or 0.5.2; the reader-lane metrics snapshots from 0.5.0 are unchanged.
- **Fleet operator / SRE** — no deployment, supervision or collector surface changes; the snapshot read is a library API, not a topology feature.
- **Python developer** — no Python-facing change in either patch.

---

## Upgrading

1. Bump all eleven crates to `0.5.2` together — the workspace version is the single source, and a mixed set is not supported.
2. Move any multi-statement read that must be self-consistent to `read_snapshot` / `read_snapshot_async`, importing `SqlReader` from `sc_runtime_db_sqlite::sync`.
3. Regenerate template projects created before 0.5.1 to pick up the self-contained contract and the `cron` → database requirement.
4. Nothing to remove: 0.5.1 and 0.5.2 remove no public API. The 0.5.0 breaking changes remain the last migration you owe — see the [v0.5.0 announcement](sc-runtime-v0.5.0.md).
