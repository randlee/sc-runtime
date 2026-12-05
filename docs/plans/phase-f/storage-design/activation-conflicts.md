# ADR-RUN-0023: known conflicts with Active text

Read by: the change that makes ADR-RUN-0023 Active (decision 13). Deleted by that change.
Each line names Active text that the change must edit. The list comes from three hexide reviews and is not proven complete; decision 13 of the ADR gives the search that builds the full review set.

- NFR-CRON-0002, ADR-RUN-0016 decision 7 and ADR-RUN-0306: the first-release SQLite schema at version 1 with semantic schema checks; the version moves to the `schema_versions` row of `sc-cron` (ADR-RUN-0024), and whether the structural check stays is not decided.
- REQ-RUN-0314: the generated copy adaptor creating the shared remote tables in SQLite; ADR-RUN-0024 gives no schema owner for those tables yet.
- REQ-RUN-0302: the widget table migration under `migrations/`, replaced by the application's schema spec (REQ-RUN-0333).
- REQ-DBSQ-0001: '`rusqlite` with the `bundled` feature, and no other dependency. It depends on no other workspace crate.'
- REQ-DBSQ-0002: the list of four public items; `SqliteWriter` moves from the crate root to the module `blocking`.
- REQ-DBSQ-0003: 'The writer thread is the only caller of rusqlite' holds for the write connection only once readers exist.
- REQ-DBSQ-0005: 'Template `store-sqlite` does not name this crate.'
- The headers of `docs/sc-runtime-db-sqlite/requirements.md` and `docs/sc-runtime-db-sqlite/architecture.md`, which name ADR-RUN-0012 as the contract, and the body of that architecture file.
- NFR-CRON-0001: `rusqlite` in the allowed list, and 'no other workspace crate is allowed'.
- REQ-CRON-0001: the dependency sentence.
- REQ-CRON-0004: 'The bundled store creates one schedule table. A test writes a row without constructing `SqliteWriter`.'
- REQ-CRON-0020 and REQ-CRON-0021, when a bounded read is recorded (ADR-RUN-0023 decision 14, Q2).
- `docs/sc-cron/architecture.md`, which describes the old store.
- REQ-RUN-0005 and ADR-RUN-0003 decision 1: the `sc-runtime-db-sqlite` and `sc-cron` rows of the edge table and the `allowed_dependents` sentence.
- The scope table of `docs/requirements.md`: the rows 'SQLite batched write actor inside template `store-sqlite`' and 'Library rusqlite writer'.
- REQ-RUN-0301: the `store-*` entries of the generated tree.
- REQ-RUN-0308: every row and acceptance item of the generated `store-sqlite` crate, with its migrations (replaced by ADR-RUN-0024), and its queries and offline data, which go with `query!` (owner, 2026-12-02).
- REQ-RUN-0307 point 4 (`db-prepare`), which goes with `query!` (owner, 2026-12-02).
- REQ-RUN-0321: 'Each database engine's SQL is in that engine's store crate' and its acceptance item 1.
- REQ-RUN-0322: 'from the store building blocks'.
- REQ-RUN-0326: the store crate named for each layout.
- NFR-RUN-0002: the 'store query function' row ('awaits an `sqlx::Pool`').
- ADR-RUN-0008: the source of the sentence on the SQLite write actor.
- ADR-RUN-0013: its title, its Related line on separate rusqlite connections, the opening words of decision 3, and its sentence on the crate creating that table (replaced by ADR-RUN-0024).
- ADR-RUN-0301: the lead sentence of decision 1 ('bound to exactly one sqlx driver'), its 'Migrations' row (replaced by ADR-RUN-0024), its 'Offline query data' row, which goes with `query!`, its 'URL variable' row as far as it served `query!`, its 'Enforced by' line, and the two Alternatives entries named in decision 12.
- ADR-RUN-0303 decision 1: the `store-*` row and the missing adapter edges of the `daemon` row.
- ADR-RUN-0305 and ADR-RUN-0307: the parts named in decision 12.
- `docs/sc-runtime-db-sqlite/architecture.md`: the error table row for `DBSQ.QUEUE_FULL` ("write queue full"); the code now means a write that the writer channel did not admit by its admission deadline, with the kind `Timeout` (REQ-DBSQ-0007, REQ-DBSQ-0014).
