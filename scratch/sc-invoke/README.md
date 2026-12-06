# sc-invoke phase-h prototype

Spec revision 3: `plan/phase-h` at `d29260a26d90b1899b842579b3e3aaac07907255`, PRD section 4 and canonical `docs/sc-invoke/requirements.md` REQ-INV-0001..0009. Base: `integrate/phase-h`, initially `f7712deada44089a527491771cf949d313ca864d`. This implements the invocation records in an isolated scratch workspace; it does not migrate existing cron/app consumers.

## Design and size

The private supervisor adapts `crates/sc-cron/src/process.rs` at the base: process-wrap group/job ownership, kill-on-drop, concurrent input/drain/wait, real-OS-clock bounded reaping, and interrupted-read retry. Cron logging/correlation, inherited-environment choices and TempCwd are removed. The crate is async only, with no mode feature flags or sync facade.

Both streams retain at most `MAX_OUTPUT_BYTES = 65,536` bytes and continue draining excess. A successful process whose stdout overflowed returns `BadOutput { item }` for its first incomplete line. Nonzero/signal exits remain `Exited`, including Python exceptions/crashes; `ProcessInvoker` has no `Panicked` path. If a process both fails and overflows stdout, `Exited` takes precedence: this interprets the JSON parsing/overflow contract as applying to exit 0, preserving REQ-INV-0006's failed-exit result.

Timeout and cancellation use the same supervisor termination branch. Kill/reap failures append concrete detail to the original `TimedOut`/`Cancelled` error rather than replacing its kind. Reaping uses a native-clock 5-second bound; dropping an unfinished future kills its group/job and leaves reaping to Tokio.

**sc-lint 0.8.9: 543 production lines against budget 600**, all four src files and the reused supervisor counted, no exclusions or subtraction. Breakdown: invoker 77, lib 82, process 212, spec 172. Unit tests are 104 separate lines in src; integration tests are outside src. The explicit-member scratch workspace exists because this sc-lint version discovers crates from workspace members (an empty `[workspace]` would count zero).

The public root items match the PRD. `InvokeError`'s capped construction helper is private; Clone/serde/comparison implementations support registry/storage callers. There are no public async/sync namespaces. Because the PRD exposes error fields, a caller can construct oversized errors directly; this crate caps every error it constructs.

## Record coverage and deterministic proof

| Record | Real happy path and failure coverage |
| --- | --- |
| REQ-INV-0001 | External integration test invokes a process and distinct custom invoker through trait objects; malformed spec is rejected. |
| REQ-INV-0002 | A distinct duplicate implementation is refused and the original implementation still runs; unknown kind returns None. |
| REQ-INV-0003 | One JSON stdin document plus EOF; ordered objects/blank lines; malformed/non-object lines; real 1 MiB stdout/stderr; first incomplete line; generic drain verifies exactly 65,536 bytes retained while consuming excess. |
| REQ-INV-0004 | An isolated test-daemon subprocess receives `SECRET=x`, invokes a child with `{A:1}`, and checks SECRET/HOME/fixture state are absent. No test mutates the shared process environment. Separate full-key comparison explicitly supplies macOS's OS-injected encoding value, as permitted by revision 3. Invalid env entries are rejected. |
| REQ-INV-0005 | Literal `$(echo hi)` argv and a real private cwd; executable spawn failure. |
| REQ-INV-0006 | Real nonzero exit/stderr, signal exit with None, long ASCII stderr exact 4,096-byte message, UTF-8-safe truncation. Native/Python failures remain Exited. |
| REQ-INV-0007 | Parent/grandchild readiness socket followed by controlled cancel and dropped future; EOF proves the helper-held socket handles closed. Private controlled expiry drives the same real native tree termination as timeout. Separate manual-clock timer test has no native I/O. Unit fault inputs verify kill/reap failure text. |
| REQ-INV-0008 | Actual Python JSON echo and exit 2 through the shared execution path; invalid Python spec rejected. |
| REQ-INV-0009 | Complete normal/build/dev dependency tree contains no Monty package. |

Four unit tests and nine integration tests pass. Strict all-feature/all-target Clippy and the x86_64-pc-windows-msvc cross-check pass. No sleeps, timing retry loops, load-based assertions or event-loop-order success proxies are used. Real process I/O uses real time and a failure-only 1,800-second hang guard.

REQ-INV-0007 also has an unmet literal universality on Unix: a process group contains the child and descendants that retain the inherited group, but a descendant can deliberately call `setsid()` (or otherwise leave the group) and escape its kill. This is the existing limitation explicitly documented by the original `crates/sc-cron/src/process.rs` supervisor, not a new containment mechanism. This prototype guarantees killing the inherited Unix process group, or the Windows job object through process-wrap; it does not prove the record's literal "every process it starts" for escaping Unix descendants. The tests use descendants that retain their inherited group. No cgroup, sandbox, or extra containment scope has been added. The record needs a Unix process-group qualification; this gap is not claimed closed.

REQ-INV-0007's literal acceptance examples are not claimed: a fixed 1 ms timeout cannot also guarantee a spawned OS helper has printed readiness under arbitrary load, so the proof separates the timer selector from the same real termination path driven after readiness. Also killing/reaping the immediate child cannot synchronously reap an orphan grandchild PID; that belongs to the OS reaper. The controlled EOF proof demonstrates the blocked helper processes are no longer executing, and completed supervision waits for its own child. There is no timing poll that pretends to prove immediate orphan-PID removal. The termination path is implemented within inherited group/job membership; the universality and acceptance-wording gaps above are reported for review.

## Reproduce

```sh
CARGO_TARGET_DIR=/tmp/phase-h-sc-invoke-target CARGO_BUILD_JOBS=2 cargo test --manifest-path scratch/sc-invoke/Cargo.toml --all-features
CARGO_TARGET_DIR=/tmp/phase-h-sc-invoke-target CARGO_BUILD_JOBS=2 cargo clippy --manifest-path scratch/sc-invoke/Cargo.toml --all-features --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/phase-h-sc-invoke-target CARGO_BUILD_JOBS=2 cargo check --manifest-path scratch/sc-invoke/Cargo.toml --target x86_64-pc-windows-msvc
just setup
PATH="$PWD/.sc-lint/venv/bin:$PATH" sc-lint lint line-counts --root scratch --config sc-lint.toml --json
cargo tree --manifest-path scratch/sc-invoke/Cargo.toml --all-features -e normal,build,dev
```

Out of scope: generated app/cron migration (PRD H3), new storage traits (H4), release benchmarking (H6) and publishing. Windows job-object behavior is implemented through the reused process-wrap path; runtime execution on Windows remains unverified on this macOS host. No record implementation is replaced by a placeholder or a fabricated success result.
