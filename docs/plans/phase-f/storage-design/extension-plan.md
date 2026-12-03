# Storage port: extension plan

Asked for by the owner in issue randlee/sc-runtime#240. This is a plan, not a set of decided records: each wave becomes requirements when it is taken up, and each is filed as its own bead. Delete this file when the last wave has its records.

Counts are operations of `operation-inventory.md` that name the feature as a blocker (atm-core at 08db61f4 / sc-agent at 7994c8f8). One operation can count under several features, so the counts do not add up.

## Now (decided, in the records)

| Item | Record | Operations it unblocks |
|---|---|---|
| Composite key: a key is an ordered list of columns | REQ-STO-0001, REQ-STO-0002 | atm-core 110 (the only blocker for 81), sc-agent 2 |
| Raw query kept on `SqliteWriter` (`execute`, `transaction`) | REQ-DBSQ-0014 | the SQLite path for SQL the port cannot express |

## Not decided: where the bounded read belongs

The counts above assume a bounded read (`read_where` with `=`, `<`, `<=`, `>`, `>=`, `IN`, one order column and a limit), `delete` by key and `count`. No record holds them, and the owner's answer does not name them. REQ-CRON-0021 needs a bounded read and REQ-CRON-0022 needs a count, so `sc-cron` cannot move onto the port before they exist. Whether they are built with composite keys or as the first wave is not decided.

## Waves, in order

| Wave | Feature | Operations it unblocks |
|---|---|---|
| 1 | Wider filter: `!=`, `IS NULL`, `IS NOT NULL`, `LIKE`, `OR`, several ORDER BY columns | atm-core: `!=` 15, `OR` 11, `IS NULL` 10, `LIKE` 6, several order columns 7 |
| 2 | `update_where` and `delete_where` | atm-core: update by filter 5, delete by filter 6 |
| 3 | Engine-assigned id returned from an insert | atm-core 5, sc-agent 1 |
| 4 | Per-engine query escape: SQL text with typed parameters and typed rows, on each adapter | atm-core: SQL functions 10, joins 8, subqueries 8, full-text search 2; sc-agent: 4 entry points that take caller SQL |

## Raw query surface

- Kept by the owner for the complex queries that Python consumers do not plan ahead. It is a known backdoor.
- Rust, today: `SqliteWriter::execute` and `SqliteWriter::transaction`, under the feature `blocking` of `sc-runtime-db-sqlite` (REQ-DBSQ-0014).
- Rust, wave 4: the query escape on each adapter, which also gives Postgres and MySQL a raw path.
- Wheel: wave 4 is what the wheel exposes to Python consumers. The wheel's interface is not designed here.
- The typed path is not changed by it: `Storage<T>` and `AtomicStorage` take no SQL text (REQ-STO-0002), and SQL text given to `SqliteWriter` runs on the one writer of its database.

## Out of scope

PRAGMAs stay inside the adapter. Moving atm-core and sc-agent onto the crate is later work.
