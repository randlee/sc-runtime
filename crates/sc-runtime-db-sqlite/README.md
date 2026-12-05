# sc-runtime-db-sqlite

SQLite substrate copied from atm-core `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`.
The imported tree is sc-runtime commit `4aee24a`, formatted by `b98c850`.
The public facade contains `SharedDb`, `SharedReadPoolConfig`,
`SqliteObservability`, `SqliteObservabilityEvent` and
`SqliteObservabilityOutcome`.

`SharedDb::new` opens a file database with one writer and a bounded reader pool.
`SharedDb::open_in_memory_with_observability` opens a shared-memory database.
With the default `async` feature, `SharedDb` implements `Storage<T>` for
`read`, `read_all` and `write`, and `StorageQuery<T>` for `read_where`.
Count and delete remain on hold. The implementation modules are private.

Differences from the atm-core source (REQ-DBSQ-0023):

| Files | Difference | Reason |
| --- | --- | --- |
| Imported tree at `4aee24a` | ATM message/task/schema handlers and domain fixtures were removed; generic row operations and local error/observability paths replace ATM-specific dependencies. | Keep this crate independent of ATM's application schema. The source-to-copy changes are enumerated in that commit's deviation table. |
| Copied files at `b98c850` | Rustfmt only. | Workspace formatting. |
| `src/lib.rs` | Export only the five facade items; retain internal error aliases privately. | Approved public surface. |
| `src/shared_db_reader_lanes.rs`, `src/reader_pool.rs` | Make the shared handle, reader configuration and constructors public, using the visibility changes from `07cdd62`. | Allow another crate to open the copied database. |
| `src/shared_db.rs`, `src/shared_db_reader_lanes.rs`, `src/shared_db_support.rs` | Remove test gates from the existing shared-memory constructor's supporting paths, as in `07cdd62`. | Make the public in-memory constructor available outside tests; connection behavior is unchanged. |
| `src/reader_pool.rs` | Hold test workers with release channels, advance an explicit deadline after the worker-start handshake, and hold a small SQLite query through its progress callback before interruption. The unused tool-admission port and its capacity test were subsequently removed by the wave-2 prune. | Replace tool-capacity, quarantine and interruption tests that depended on sleeps, worker-start races or CPU duration. SQLite's C progress callback is used only in the test because the safe setter requires a mutable connection, whereas reader operations receive a shared reference. |
| `src/writer/mod.rs` tests | Poll pinned batch-collection futures to `Pending` before clock advances or input changes. | Remove reliance on task scheduling after `yield_now`. Writer production behavior is unchanged. |

`Cargo.toml` and the copied native-library resolution fixture retain the
imported dependency policy; item 2 refreshes the fixture dependency edges.

The typed adapter and its file/shared-memory row fixtures come from `07cdd62`.
Its base read/write tests retain scalar, composite, nullable-key, invalid-value
and refused-write coverage. Delete cases and count assertions are not ported
while those operations are on hold. Item 4a restores the source's bounded-query
and text/null-order cases through `StorageQuery<T>` and checks rejection of
query values reused for a row type that lacks their columns.
The same source commit fixes refused writes before savepoint completion in
`writer/ops.rs`, preventing a rejected write from committing trigger effects.

Wave-2 prune, pyr ruling `01M92HBF9GYW21PBJJH0MGACK4` (`run-e0mn.47`):

| Files | Removed copied items | Reason |
| --- | --- | --- |
| `src/reader_pool.rs` | Reader metric snapshots, checkpoint-health reporting and its three unread fields, tool-class admission and its unused semaphore, and synchronous submit ports. | No production caller. Remove only the items named by the `8fe1c94` diagnostics. Live counters and queue, deadline, quarantine, worker and shutdown controls remain unchanged; retained tests read the same counters directly. The tool-capacity, synchronous-compatibility and two metrics-only tests leave with those removed reader ports. |
| `src/shared_db.rs` | Uncalled compatibility/startup/tool reads, synchronous transaction entry, writer-op wrapper, error wrapper and target-path accessor. | Restore a method from `b98c850` only alongside a later production caller. The unused synchronous connection-borrow helper and its three tests leave with that compatibility port. |
| `src/shared_db_reader_lanes.rs` | Unread observer field, target accessor and unused test opener. | The writer retains its observer and owns the same serial queue; remove the handle's unused observer and queue aliases. |
| `src/shared_db_support.rs` | `ensure_column`. | Schema management belongs to the application; no library caller. |
| `src/writer/mod.rs` | Blocking submit/retry interval, synchronous reply variant and unused contention signal. | No synchronous consumer in this wave. Retained writer tests use the real asynchronous submission path and oneshot replies. |
| `src/writer/ops.rs` | Held count/delete variants, constructors, count decoding and associated SQL branches. | Those operations remain on hold. Raw SQL operations are test-only fixtures for the native writer. |
| `src/blocking/error.rs`, `src/constants.rs` | Unconstructed error variants/constructors and their unused vocabulary. | Keep the native statement error and its original source; later error work restores only what it calls. |
| `src/writer/stmt_cache.rs` | Uncalled cached-statement helper and imports. | No copied domain-specific statement method remains. |

No `allow(dead_code)` or `expect(dead_code)` suppressions are added. Later
work restores a deleted item from `b98c850` in the same commit as its caller.

The live reader-pool controls from `d833453` are retained, including metric
counter updates used by quarantine decisions. This prune does not import
`060f0f8`'s changes to live reader-pool behavior.
