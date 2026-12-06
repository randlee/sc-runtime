# monty-invoke phase-h scratch

This isolated crate tests the phase-h design at PRD revision
`efd6a83e90c0ded48ace49c6e938ce34411b7c43`, sections 4 and 5. Its draft PR
is a size proof, not a production replacement for sc-cron. The old workspace
and application wiring are untouched.

The public types are `MontyInvoker` and `HostFn`. The dependency is the real
sc-invoke scratch implementation, Git-pinned at
`0b4bfad9bcc70ef5ae829b79f7279b3b66fe2557`; there is no local path dependency. The crate implements the real
`sc-invoke` async and sync traits, with the same shared types. Source is Monty
Python whose final expression is the output list; module-level `return` is not
valid Monty syntax. A registered host function takes exactly one positional
JSON argument. Keyword/multiple-argument calling needs an explicit PRD mapping.

The implementation reuses Monty 1.6.0 and the existing sc-cron JSON conversion
at `f7712de`. `MontyRun::new` compiles each source SHA-256 once per process;
the global cache includes compilation errors. Runs clone compiled code and
use `MontyRun::start` plus actual suspension/resumption. Host registration is
instance-local, and unresolved names and unhandled OS operations are denied.
Only the supplied environment answers `os.getenv` and `os.environ`.

## What is proven

- MINV-0001: real arithmetic/input/list-of-object output, invalid output,
  script errors, async and sync dynamic trait calls.
- MINV-0002: 100 calls through different invoker instances compile one unique
  source once; repeated invalid source also compiles once.
- MINV-0003: registered echo, unknown-name and OS denial, invalid registration,
  host panic conversion, exact JSON integer boundaries.
- MINV-0004, partial: cancellation driven inside a host callback stops an actual
  infinite host-calling loop before the next resume, after the callback returns.
  Deadline and already-cancelled checks use controlled input states, not elapsed
  time as a test oracle. ResourceTracker enforces the real invocation time limit.
- MINV-0005: dependency-tree inspection must show no sc-cron dependency.

## Design gaps, not omitted tests disguised as completion

Monty 1.6 has no cancellation callback at VM resource checkpoints. Its concrete
`ResourceTracker::check_time` reads its internal wall/CPU execution clock.
Pure computation cannot observe `CancellationToken` while `MontyRun::start` or
`FunctionCall::resume` is executing. Such computation stops at its time limit,
not immediately after cancellation. The async adapter awaits the blocking
worker; it never reports cancellation by selecting away and abandoning it.
A caller dropping the future can detach that worker until its time limit.
Trusted synchronous host functions also remain cooperative and can block.

`MontyRun::start` consumes the runner and creates a fresh heap. This scratch
therefore reuses bytecode, not a warm interpreter heap. `MontyRepl` preserves
its heap, but `feed_start` compiles a new feed and `call_function` refuses host
suspensions. A production design needs a reusable compiled-call continuation
API plus an externally supplied checkpoint cancellation predicate in Monty.
That is the simpler design: one cached compiled callable and a small reusable
execution session, with this host/JSON boundary retained. Reimplementing a VM
or rewriting every script loop is not a valid substitute.

Memory limits additionally require the executable to install/arm monty-alloc,
as documented by Monty. No allocator is installed by this library.
Source caches are process-lifetime and unbounded in distinct source count;
this is the PRD's compile-once policy, not a production cache eviction policy.

## Verification and size

At the formatted scratch source, sc-lint 0.8.9 reports **380 production
lines**, **214 test lines**, across all six Rust source files. The 700-line
budget has 320 lines of headroom, but the two Monty API gaps remain unimplemented;
this is not proof the complete design fits. The global source cache/registration
is 81 production lines, execution/host handling 190, JSON conversion 63, and
async/sync adapters 25/21.

- `cargo test --manifest-path scratch/Cargo.toml --all-features`: 9 passed.
- `cargo test --manifest-path scratch/Cargo.toml --no-default-features --features sync`: 8 passed.
- async-only `cargo check` and all-target/all-feature strict Clippy: passed.
- `cargo tree --manifest-path scratch/Cargo.toml --all-features -e normal,build,dev`:
  no sc-cron dependency.
- `sc-lint lint line-counts --root scratch --config sc-lint.toml --json`:
  real inventory of six files; no missing-file or zero-file success.

Cargo's recursive Git package discovery also prints nonfatal parse diagnostics
for the repository's unrendered template manifests. Cargo metadata still returns
success and identifies the pinned `sc-invoke` Git source; the tests compile that
source, rather than a local path or a substitute API.

The tiny `scratch/Cargo.toml` wrapper lists the actual package explicitly so
sc-lint's workspace-members scanner sees it. The crate source itself remains
isolated from the old production workspace.
All source under `src/`, including both feature implementations and copied JSON
conversion, is counted; `#[cfg(test)]` code is excluded by sc-lint itself.
`src/tests.rs` carries `#![cfg(test)]`, matching its existing test-only module
in `lib.rs`. That lets sc-lint correctly classify the separately stored test
helpers: the initial 560 figure included 180 of those test lines as production.
No exclusions, packed formatting, or external `include!` files reduce the count.
The requested design budget is 700 production lines, not a reason to trim
requested behavior. `sc-invoke` is measured separately on its own branch.
