# Thin sc-cron size prototype — revision 3

This isolated, real async implementation follows the phase-h PRD section 4
and canonical REQ-CRON-0101..0112 plus ADR-RUN-0014 at plan commit
`d29260a26d90b1899b842579b3e3aaac07907255`. It starts at integration
`f7712deada44089a527491771cf949d313ca864d`; existing crates and consumers are
untouched. The shared invoker is pinned to real revision-3 implementation
`a392b6b1c1857f807882f30edf9dd966bfb00f40`.

## Size and design

After `cargo fmt`, sc-lint 0.8.9 counts **532 production lines** across all four
own `src/**/*.rs` files: 180 shared interface/codec lines and 352 scheduler
lines. Both test-only files count zero production; there are no exclusions.
This tests the canonical **async-only 900-line crate budget**. Async-only is
now the chosen design, not an omitted sync implementation. No packing or
arbitrary trimming is used.

```sh
just setup
PATH="$PWD/.sc-lint/venv/bin:$PATH" sc-lint lint line-counts \
  --root scratch --config sc-lint.toml --json
```

The persisted `next_due_at` owns occurrence progress; `last_run_at` records
completion only. A due transaction advances the cursor before invocation and
also advances it for a skipped overlap. Trigger and scheduled work use one
result operation; trigger never changes the cursor. Result persistence failure
still delivers the original result to the app and returns a storage error.

## Storage and logging stand-ins

| Planned contract | Actual allowed stand-in |
| --- | --- |
| Reader::get/select | Storage::read/read_all; list sorts by name and id |
| Writer::upsert/delete | Storage::write and StorageQuery::delete |
| Transactional and Tx::count | AtomicStorage::transaction and Transaction::count |
| Writer::insert returning key | Private sequence row incremented in the schedule insert transaction |

The private sequence table costs codec and allocation lines because today's
insert does not return an auto key; it disappears with the real Writer::insert.
It prevents key reuse after deletion. The app creates both prototype tables.
The row limit counts all schedules, including disabled rows, **inside this
same transaction**. The library default is unlimited (ADR-RUN-0014 retained
point 1); with_max_schedules installs a nonzero limit. The generated app's
configuration default is 10, not a hard-coded library cap. Lowering a configured
limit does not remove rows, and deletion immediately frees capacity.

Logging uses today's actual
`sc_command::observability::SharedCanonicalLog`, the authorized stand-in for
the PRD root export which does not exist on the integration base. No fake root
helper or H4 storage implementation is added. There is no database-client
normal dependency; the SQLite adapter/rusqlite are dev-only test dependencies.

## Verification

Use `CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/tmp/phase-h-cron-target`:

```sh
cargo test --locked --manifest-path scratch/sc-cron/Cargo.toml
cargo clippy --locked --manifest-path scratch/sc-cron/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path scratch/Cargo.toml --all --check
```

Twelve deterministic grouped tests cover:

- Actual SQLite and memory roundtrip/CRUD, unknown ids, grammar/aliases and
  unknown-kind/invalid-spec refusal before writes (0101–0104).
- Three consecutive minutes; persisted first due at an add's next boundary;
  catchup for a never-run schedule through a fresh Cron instance; due cursor
  advancement before completion and on skipped overlaps; late completion
  preserves that cursor; enabling only resets a previously disabled row
  (0105–0106).
- Trigger leaves due state untouched. The shared outcome operation records
  success/errors and still delivers the original success or failure when a
  controlled storage adapter refuses the result transaction (0107–0108).
- Distinct app-built environments reach **real process children**, and env
  refusal starts no invocation (0109).
- All/Errors/Off recording receivers, metadata-only events with no output or
  environment values (0110).
- Two held invokes receive cancel and shutdown remains pending until both
  gates release and both tasks join; manual trigger activity blocks scheduled
  overlap too (0111).
- The complete dependency tree has no Monty package (0112).
- Commit-gated competing admission snapshots: one insert fills a limit of
  one, the other retries and returns LimitReached without another row. Disabled
  rows count; deleting frees capacity; lowering leaves existing rows; an
  unconfigured library can hold more than 10 rows (ADR-RUN-0014).

Clock tests use observed-time/deadline witnesses and cancellation/commit gates,
not sleeps, scheduler turns or load. The 1,800-second timer is a failure-only
hang guard. Native SQLite/process I/O uses real clock behavior.

## Error boundary

REQ-CRON-0108 handles the actual `Result<Output, InvokeError>` returned by an
invoker. Cron does not catch a custom Rust invoker or app callback panic and
manufacture an invocation error. Such panics are bugs outside that result
contract. `Panicked` belongs to MontyInvoker's interpreter boundary under
REQ-MINV-0001; sc-cron has no Monty dependency or generic translation into it.

## Remaining scope and concrete ambiguity

**REQ-CRON-0102/0105 finite-expression endpoint:** a valid expression such as
`0 0 0 1 1 * 2020`, evaluated after 2020, has no future occurrence. The
required nonoptional Timestamp cannot represent terminal exhaustion. The
prototype currently uses Timestamp::MAX_UTC as a sentinel, **not a real first
future due time**. A test demonstrates the missing occurrence; it is not a
claim of conformance for that history. A terminal Option cursor or an explicit
exhausted-expression refusal/policy needs a canonical decision. No new public
field or record was invented to settle it.

The old never-run/completion-cursor gaps are resolved for expressions with a
future occurrence; they are no longer listed as generic omissions. Remaining
product integration is outside this scratch task: replacing the H4 stand-in,
normal workspace/daemon/transport wiring, release benchmarks and migration.
This is a reviewable size proof, not a claim that those integrations shipped.
