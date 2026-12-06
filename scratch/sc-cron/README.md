# Thin sc-cron size prototype

This is a compiling scratch implementation of the **async** phase-h cron API,
not a replacement for the existing workspace crate. It follows PRD sections
4–5 at plan commit `efd6a83e90c0ded48ace49c6e938ce34411b7c43`; its branch starts
at integration `f7712deada44089a527491771cf949d313ca864d`.

The shared invoker is a real git dependency pinned to
`0b4bfad9bcc70ef5ae829b79f7279b3b66fe2557`. Existing workspace consumers are
untouched.

## Size and design

After `cargo fmt`, sc-lint 0.8.9 reports **491 production lines** for every own
`src/**/*.rs` file: 165 shared interface/codec lines and 326 async scheduler
lines. The test file contributes zero production lines, with no exclusions.

```sh
just setup
PATH="$PWD/.sc-lint/venv/bin:$PATH" sc-lint lint line-counts \
  --root scratch --config sc-lint.toml --json
```

This is **async-only**, compared with a proposed **900-line complete crate**.
It does not prove that sync+async fits 900. There is no arbitrary trimming or
packed formatting. A single storage-generic scheduler and activity guard serve
forced and scheduled runs. A full second scheduler is avoidable only if the
eventual storage and clock contracts supply a reusable driver; a sync facade
must prove cancellation and joining rather than hide an uncancellable clock.

## Current storage mapping

| Planned contract | Actual stand-in |
| --- | --- |
| Reader::get/select | Storage::read/read_all; list sorts by name and id |
| Writer::upsert/delete | Storage::write and StorageQuery::delete |
| Transactional | AtomicStorage::transaction and borrowed Transaction |
| Writer::insert returning a key | Private sequence row incremented with schedule insert in one transaction |

The sequence/table is the explicit cost of today's missing returned auto key.
It prevents id reuse after deletion and disappears when Writer::insert returns
the key. The app creates both prototype tables. There is no normal dependency
on a database client: rusqlite and SQLite are dev-only for real native tests.

## Verification

Use `CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/tmp/phase-h-cron-target`:

```sh
cargo test --locked --manifest-path scratch/sc-cron/Cargo.toml
cargo clippy --locked --manifest-path scratch/sc-cron/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path scratch/Cargo.toml --all --check
```

Seven grouped tests exercise:

- **0101/0104:** actual MemoryStorage and SQLite add/list/disable/remove,
  field roundtrip and missing-id failures.
- **0102/0103:** all aliases, six/seven-field grammar, five-field refusal,
  unknown kind and bad spec before writes; a commit gate forces competing add snapshots and a retry, producing distinct
  transaction-owned ids.
- **0105/0106:** a manual clock drives three minutes and ten-minute catchup;
  held invokes skip later due times; disabled rows do not run; a stored previous
  completion catches up once after restart.
- **0107/0108/0109:** trigger preserves the due cursor, app-specific environment,
  output delivery, persisted success/error, env refusal without invocation,
  and caught invoker panic delivered as Panicked.
- **0110:** All/Errors/Off real recording receivers; emitted fields contain id,
  outcome and duration, without environment values or output lines.
- **0111:** two invoke futures held by controlled gates both receive cancel;
  shutdown remains pending until both are released and joined. A manual
  trigger also prevents a scheduled overlap.
- **0112:** normal dependency tree has no Monty package.

The manual clock reports observed time and its requested future deadline.
Tests wait for that state witness, never sleeps, scheduler turns or load. The
1,800-second timer is failure-only hang protection. SQLite uses real native
I/O and real clock behavior.

## Omissions and design gaps

- **No sync implementation or fake sync feature.** Only a real async Cron is
  exported. The full sync/async surface and `src/sync/` remain unimplemented.
- ManualClock is private test code rather than a published test-utils helper.
- Logging uses today's real
  `sc_command::observability::SharedCanonicalLog`; the PRD root path does not
  exist at the integration base.
- The public Schedule stores neither creation nor next-due time. A never-run
  row after restart cannot distinguish fresh creation from missed due times.
  This prototype starts at its next future occurrence; that downtime history
  is **not solved**.
- `last_run_at` stores completion time. Restart after a run spanning another
  due occurrence can skip that occurrence. Persist an occurrence/cursor
  separately or explicitly choose that policy before claiming complete
  downtime semantics; no extra public record or field is invented here.
- No daemon wiring, transport command registration, release hook benchmark,
  external-process cleanup proof or production migration is included. Test
  invokers are not presented as live external-process evidence.

This proves a small async scheduler and exposes model costs. It does not claim
all phase-h records or the full 900-line sync+async crate are delivered.
