# Revision 3 storage and SQLite signature proof

Branch `scratch/sc-storage`, based on `integrate/phase-h` at
`f7712deada44089a527491771cf949d313ca864d`. Specification: phase-h revision 3
at `d29260a26d90b1899b842579b3e3aaac07907255`, PRD section 4 and canonical
REQ-STO-0101..0106, REQ-DBSQ-0101 and ADR-RUN-0026. This isolated workspace
contains `sc-storage` 0.0.0 and an adapted `sc-runtime-db-sqlite` 0.0.0.
The existing product workspace and consumers are unchanged.

## Compiling contract and native execution

`Reader`, `Writer`, `Tx` and `Transactional` are implemented in separate
`src/async/` and `src/sync/` folders, one mode per build. The async closure
has the PRD's `for<'t> FnMut(&'t mut Self::Tx) -> BoxFuture<'t, Result<R, E>>`
shape. `async-trait` supplies Send boxed method futures. The synchronous
closure is `FnMut(&mut Self::Tx) -> Result<R, E>`. Neither closure needs
`'static` inputs. A separate compiler probe rejects overlapping operations
through the exclusive handle with E0499.

The SQLite fork retains the existing copied native writer, readers and
transaction bridge. `SqliteTx` owns the existing native `Driver` channel;
it does not retain a borrowed rusqlite or legacy `Transaction<'a>`. The
native bridge owns the real rusqlite transaction and executes typed and raw
commands on that same connection. This satisfies the associated-type shape
without a lifetime parameter or unsafe code.

The new storage package copies the existing Error/Value code into its own
measured source. The fork retains the old storage dependency for old ports
and converts values/errors at the new port boundary; the compatibility code
is included in the SQLite count. Generated inserts omit the generated
column and use SQLite RETURNING. Caller-owned keys are returned in
KEY_COLUMNS order. Key-shape validation happens before commit.

Raw SQL binds positional parameters. A SQLite authorizer, installed before
borrowing the transaction, denies transaction/savepoint control only while
a raw statement is prepared. This uses SQLite's parser and therefore also
rejects commented COMMIT/ROLLBACK/SAVEPOINT text. Internal savepoints and
adapter commit/rollback remain permitted.

The retry limit is **five total attempts**. Each write conflict causes the
actual native transaction to roll back before the closure is called again.
Exhaustion returns `Conflict` with `retryable()` true. A rollback or commit
failure is returned rather than reported as success. Dropping the owned
handle closes its command channel and leaves rollback to the native owner.

## Verification

Use `CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/tmp/phase-h-storage-target`:

```sh
cargo test --locked --manifest-path scratch/Cargo.toml -p sc-runtime-db-sqlite@0.0.0 --test revision3
cargo test --locked --manifest-path scratch/Cargo.toml -p sc-runtime-db-sqlite@0.0.0 --test revision3 --no-default-features --features sync
cargo test --locked --manifest-path scratch/Cargo.toml -p sc-runtime-db-sqlite@0.0.0 --lib
cargo clippy --locked --manifest-path scratch/Cargo.toml -p sc-runtime-db-sqlite@0.0.0 --all-targets -- -D warnings
cargo clippy --locked --manifest-path scratch/Cargo.toml -p sc-runtime-db-sqlite@0.0.0 --all-targets --no-default-features --features sync -- -D warnings
cargo fmt --manifest-path scratch/Cargo.toml --all --check
just setup
PATH="$PWD/.sc-lint/venv/bin:$PATH" sc-lint lint line-counts --root scratch --config sc-lint.toml --json
```

Five grouped revision-3 tests pass in each mode. They exercise:

- **STO-0101/0102:** a Reader-only wrapper using the shared reader test suite;
  generated and composite caller-owned keys, upsert, delete and delete_where;
  typed refusals for bad keys, columns, duplicate keys and invalid values.
- **STO-0103:** all ten predicates, AND, empty IN, two-column ordering and
  limit/offset against actual SQLite in both modes.
- **STO-0104:** typed inserts and raw deletes roll back together; typed delete
  through `&mut Tx`; closure write conflicts produce two calls/one committed
  result, and exhaustion makes exactly five attempts. Test-only counters
  observe retries while every attempt performs real SQLite writes.
- **DBSQ-0101:** parameterized JOIN, SQL-looking text retained as data,
  typed/raw commit and rollback, authorizer refusal of transaction escape,
  deferred-constraint commit failure, and a generated-key shape refusal
  leaving no row committed.

The fork's 88 existing async unit tests also pass. Tests use actual native
SQLite and controlled inputs; no sleeps, races or load thresholds are used
as success conditions. The temporary record-directive, overlapping-borrow
and conflicting-feature probes deliberately fail; their diagnostics are in
`evidence/`.

## Official production counts and budget result

After cargo fmt, sc-lint **0.8.9**, with **zero exclusions**, counts every
Rust file in each package's `src/` tree:

| Package | Measured production | Proposed budget |
| --- | ---: | ---: |
| new sc-storage | 303 | 550 |
| entire adapted SQLite fork | 4,815 | 3,922 + 150 |

The provided 3,922 SQLite baseline used the old root exclusions for
`constants.rs` (6 production lines) and dev-only `test_util.rs` (12). An
independent count of the exact base source with **the same zero-exclusion
counter** is **3,940**. Thus this fork is **+875** on the matched baseline,
or **+893** relative to the PRD's supplied 3,922. Both comparisons are shown;
no source is removed from the denominator. Machine-readable source-file
inventories are retained in `evidence/` and `artifacts/findings/line-counts/`.

The +875 matched-counter increase is:

| Component | Production delta |
| --- | ---: |
| new shared typed/raw SQL construction, validation and legacy conversions | +290 |
| async contract, transaction and typed/raw dispatch | +254 |
| sync contract, transaction and typed/raw dispatch | +202 |
| SQLite authorizer raw-control guard | +31 |
| native raw query/write command support in writer/ops.rs | +90 |
| bridge visibility, module exports and authorizer installation | +8 |
| Total | +875 |

The raw extension shares native dispatch, SQL construction, conversion and
terminal ownership with the new typed port. Its authorizer, native raw
commands and public query/execute methods all remain in this count. A
standalone raw-only <=150 result is **not proven**; the complete adaptation
is over that allowance. No shared plumbing is allocated away to claim a
pass. The cost comes from retaining legacy ports while adding a second
contract plus both mode implementations. The simpler final design is to
migrate the copied adapter to one new contract, remove old ports and value
conversions, and reuse native batched submission with generated-key returns
for ordinary writes. This prototype is not trimmed to make the number fit.

The new public Filter/Query accessor methods (`terms`, `filter`, `ordering`,
`page`, `validate`) expose the information an adapter needs while fields
remain private. These and public `SqliteTx` are explicit additions to the
PRD's abbreviated listing, included in the counts.

## Records still outside this proof

- **REQ-STO-0106 is unmet:** sc-lint-attributes 0.8.9 rejects the requested
  `record("ID")` directive with `DIRECTIVE.SITE_ALLOW.UNKNOWN_ELEMENT`.
  The PRD names this upstream dependency; no replacement annotation is
  invented here.
- **REQ-STO-0103 SQLx acceptance** is outside this SQLite signature task.
  The same operators are tested on SQLite; no new SQLx adapter or SQLx
  conformance claim is made.
- **REQ-STO-0105's older both-flags acceptance** conflicts with the latest
  explicit instruction, "only one flag at a time". This proof follows that
  instruction and rejects a build enabling both modes. Each mode builds and
  passes separately.
- **NFR-RUN-0101 performance** is unmeasured. New ordinary operations route
  through the owned transaction bridge; they do not yet reuse the old
  ordinary-write batch admission path. Retaining the copied writer does not
  prove unchanged throughput for this new port. No benchmark is claimed.
- Generated-app/beads-cache migration, production packaging and the final
  removal of the old storage ports are not part of H19's signature proof.
  Existing consumers remain on the original workspace contracts.

All requested storage signatures compile and real same-transaction SQLite
behavior is exercised in both modes. This is a feasibility/size result,
not certification of the +150 adaptation budget or the full phase-h rollout.
