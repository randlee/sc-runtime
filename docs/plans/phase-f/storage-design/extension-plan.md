# Storage port: extension plan

Asked for by the owner in issue randlee/sc-runtime#240. This is a plan, not a set of decided records: each wave becomes requirements when it is taken up, and each is filed as its own bead. Delete this file when the last wave has its records.

Counts are operations of `operation-inventory.md` that name the feature as a blocker (atm-core at 08db61f4 / sc-agent at 7994c8f8). One operation can count under several features, so the counts do not add up.

## Now (decided, in the records)

| Item | Record | Operations it unblocks |
|---|---|---|
| Composite key: a key is an ordered list of columns | REQ-STO-0001, REQ-STO-0002 | atm-core 110 (the only blocker for 81), sc-agent 2 |
| Raw query kept on `SqliteWriter` (`execute`, `transaction`) | REQ-DBSQ-0014 | the SQLite path for SQL the port cannot express |
| Bounded `read_where` (`=`, `<`, `<=`, `>`, `>=`, `IN`, `IS NULL`, `IS NOT NULL`, one order column, a limit), `count`, `delete` by key | REQ-STO-0012 | the base the counts of this file assume; `sc-cron` and the read benchmark; atm-core `IS NULL` 10 |

The architecture review ruled on 2026-12-02 (20:50) that the bounded read, the count and the delete by key are in the contract now. The review ruled at 21:20 that `IS NULL` and `IS NOT NULL` are in the contract now too. The rest of the wider filter stays wave 1.

## What `sc-cron` needs before it can leave `ScheduleStore`

From part 4 of the inventory: 19 run-time operations, 13 expressible with the 7-method set, 6 not.

| Need | Operations | Source |
|---|---|---|
| Bounded read and count | REQ-CRON-0021, REQ-CRON-0022 | REQ-STO-0012 |
| `IS NULL` and `IS NOT NULL` on `ended_at` | 4: the active list, the row-limit count, the Active and the Ended page | REQ-STO-0012 (`IsNull`, `IsNotNull`; architecture review, 2026-12-02 21:20); no column repeats the state |
| Engine-assigned id | 1: the insert reads `last_insert_rowid()` | not needed: `sc-cron` assigns the id inside the insert transaction (REQ-CRON-0022; architecture review, 2026-12-02) |
| PRAGMA | 1 | stays in the adapter and the migration library |

Six guarded updates of one row are a read and a write inside one transaction.

## Waves, in order

| Wave | Feature | Operations it unblocks |
|---|---|---|
| 1 | Wider filter: `!=`, `LIKE`, `OR`, several ORDER BY columns | atm-core: `!=` 15, `OR` 11, `LIKE` 6, several order columns 7 |
| 2 | `update_where` and `delete_where` | atm-core: update by filter 5, delete by filter 6 |
| 3 | Engine-assigned id returned from an insert | atm-core 5, sc-agent 1 |
| 4 | Per-engine query escape: SQL text with typed parameters and typed rows, on each adapter | atm-core: SQL functions 10, joins 8, subqueries 8, full-text search 2; sc-agent: 4 entry points that take caller SQL |

## Raw query surface

Kept by the owner for the complex queries that Python consumers do not plan ahead. It is a known backdoor.

- Rust, today: `SqliteWriter::execute` and `SqliteWriter::transaction`, under the feature `blocking` of `sc-runtime-db-sqlite` (REQ-DBSQ-0014). They are write requests of the one writer.
- Rust, wave 4: the query escape on each adapter, which also gives Postgres and MySQL a raw path.
- The typed path is not changed by it: `Storage<T>` and `AtomicStorage` take no SQL text (REQ-STO-0002).

## Wheel raw-query interface (design accepted by the architecture review, 2026-12-02; not yet a record)

Two wheels ship a raw query today; part 3 and part 4 of the inventory describe them with file and line.

| | atm-core `atm_query` | sc-agent `sc_agent.decidr` | Proposed here |
|---|---|---|---|
| Entry | `open_readonly(path)`, `.query(sql, parameters)` | `reader(root)`, `.query(sql, params, versions)`; a writer `database()` with `execute` | `reader(location)`, `.query(sql, params, versions, limits)` |
| Raw writes from Python | no | yes | no |
| Rows | `list[dict]` by column name | list of lists, column names dropped | column names once, rows as lists |
| Failure | exception with `.code` | result value with an error id | result value, as `sc-config`'s wheel |
| Read-only | open flag, `query_only`, authorizer, statement check, one statement | open flag, authorizer, rollback after each query | all of atm-core's |
| Limits | fixed: 10,000 rows, 8 MiB, 3 s | 5 s, no row or size limit | the same three, as options with atm-core's values as defaults |
| Schema guard | none | `versions={owner: version}` | `versions`, checked against `schema_versions` (ADR-RUN-0024) |
| Blob values | yes | a blob fails the query | yes |

Proposed interface, one Rust crate that an application's wheel re-exports (the crate name is not decided):

1. `reader(location)` returns a `Reader`. The location is a SQLite path, or a server URL once wave 4 exists. It opens nothing that can write.
2. `Reader.query(sql, params=(), *, versions=None, max_rows=10000, max_bytes=8388608, timeout_s=3.0)` runs one statement and returns a result value: `{"ok": True, "value": {"columns": [...], "rows": [[...], ...]}}` or `{"ok": False, "error": {"code", "message", "recovery"}}`.
3. Parameters are positional: `None`, `bool`, `int`, `float`, `str`, `bytes`. Cells come back as the same types.
4. Read-only is enforced by the engine and not by reading the SQL text. On SQLite: a connection of its own opened read-only with `query_only`, an authorizer that allows reads and functions only, a check that the prepared statement is read-only, and one statement per call. On a server engine: a read-only transaction.
5. A query over a limit returns an error and no partial rows. The codes are the `StorageError` codes, with `Timeout` for the deadline.
6. `versions` names the schema version the caller's SQL was written for, per schema owner. A mismatch returns `SchemaMismatch` before the SQL runs.
7. The interpreter lock is released while the query runs. atm-core holds it.
8. The reader's connection is not the writer and not a connection of the reader pool, so a slow raw query cannot hold a typed read or a write.
9. Build: `pyo3` with `abi3-py311`, built with `maturin`, as `sc-config-py`.

Four choices of this design were accepted by the architecture review on 2026-12-02 (20:50): no raw write from Python; a result value in place of an exception; the limits are options, with atm-core's values as defaults; one crate that applications re-export.

Not designed: the crate's name and place in the layer table, an async Python form, and paging of results.

## Out of scope

PRAGMAs stay inside the adapter. Moving atm-core and sc-agent onto the crate is later work.
