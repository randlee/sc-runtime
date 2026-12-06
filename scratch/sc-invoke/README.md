# sc-invoke scratch size proof

Spec: `plan/phase-h` at `efd6a83e90c0ded48ace49c6e938ce34411b7c43`, PRD sections 4/5, REQ-INV-0001..0009. Base: `f7712deada44089a527491771cf949d313ca864d`. This is a standalone scratch workspace, not a migration of the existing daemon or cron crate.

## Implementation and size

The private supervisor adapts `crates/sc-cron/src/process.rs` at the base: process-wrap group/job ownership, kill-on-drop, concurrent input/drain/wait, bounded real-OS-clock reaping, and interrupted-read retry. Cron logging/correlation, inherited-environment choices and TempCwd are removed because this interface has no use for them. stderr is retained up to 4 KiB; stdout remains uncapped because the proposed interface has no output-size limit. The launch-path resolver is a smaller adaptation, not a token-exact copy.

Default `async` exports the PRD's trait and invokers at the root; `sync` mirrors them in `sync`, or the root when async is disabled. Both enabled exposes root async plus explicit sync. Blocking callers use a dedicated runtime thread over the same supervisor, rather than duplicate lifecycle logic.

`sc-lint 0.8.9 lint line-counts --root scratch --config sc-lint.toml --json`: **591 production lines vs budget 600**. The denominator is every Rust file in `sc-invoke/src`, both feature modes and the reused supervisor, with no exclusions or hand subtraction. Breakdown: lib 88, async 77, process 167, spec 160, sync 99. Tests are separate. The scratch workspace wrapper exists because this sc-lint version discovers crates from explicit workspace members; an empty `[workspace]` silently counts zero.

The count fits for this implementation, but does **not** prove the complete PRD fits: the omissions below still require decisions/implementation. A shared generic registry could remove duplication between the async and sync registries; arbitrary formatting compression has not been used.

## Real verification

```sh
CARGO_TARGET_DIR=/tmp/phase-h-sc-invoke-target CARGO_BUILD_JOBS=2 cargo test --manifest-path scratch/sc-invoke/Cargo.toml --all-features
CARGO_TARGET_DIR=/tmp/phase-h-sc-invoke-target CARGO_BUILD_JOBS=2 cargo check --manifest-path scratch/sc-invoke/Cargo.toml --no-default-features --features sync
CARGO_TARGET_DIR=/tmp/phase-h-sc-invoke-target CARGO_BUILD_JOBS=2 cargo clippy --manifest-path scratch/sc-invoke/Cargo.toml --all-features --all-targets -- -D warnings
just setup
PATH="$PWD/.sc-lint/venv/bin:$PATH" sc-lint lint line-counts --root scratch --config sc-lint.toml --json
cargo tree --manifest-path scratch/sc-invoke/Cargo.toml --all-features -e normal,build,dev
```

Tests cover the object-safe registry and duplicate preservation/unknown kind/invalid spec (0001/0002); JSON stdin/EOF, two objects and malformed/non-object output with line numbers (0003); full environment-key comparison and invalid environment refusal (0004); literal argv/cwd (0005); native nonzero/signal outcomes and UTF-8-safe stderr cap (0006); a manual Tokio clock for the timer alone, pre-cancel refusal, and real Unix parent/grandchild readiness/socket-EOF proof for cancellation and dropped futures (0007); actual Python success/nonzero exit and validation (0008). The dependency tree contains no Monty package (0009). No sleeps or runtime-order completion assumptions are used. Native process I/O tests use real time; the paused-clock unit has no native I/O. 1 unit + 7 async integration + 1 sync integration tests pass on macOS.

## Gaps and API additions

- **0004 is not fully satisfied on macOS:** the environment test first exposed that native/Python startup injects or overwrites `__CF_USER_TEXT_ENCODING`, even with `env_clear`. The passing full-key test supplies its actual platform value explicitly. An absent/different value is not exact-map isolation; no exemption or production workaround has been implemented. Linux behavior has not been independently run here.
- **0006 panic classification is partial:** native signal exits are `Exited { code: None }` and Python uncaught exceptions are ordinary nonzero `Exited`, not `Panicked`. The sync supervisor-thread panic maps to `Panicked`; there is no protocol to distinguish a process hook panic from another nonzero exit. The PRD needs a panic-signaling protocol or a simpler uniform exit-error rule.
- The timeout branch is tested with a manual-clock internal checkpoint; real process-tree cleanup is tested via cancellation and future-drop. A combined paused-clock/native-process test is deliberately absent. Windows job-object code is reused but has not been built or executed on Windows in this proof.
- The Python wrapper shares process execution but does not classify interpreter crashes separately. Executable lookup uses the launcher's PATH before clearing the child environment, as today's supervisor does.
- Extra public conveniences beyond the literal PRD listing: `InvokeError::new` (shared 4-KiB error construction), `Default` on registries, serialization/clone/comparison conversions and the explicit `async`/`sync` namespaces. Public error fields still permit callers to construct oversized messages themselves; the cap is enforced on errors constructed by these invokers.
- No migration, generated-app wiring, benchmark, publishability or production-ready completion is claimed.
