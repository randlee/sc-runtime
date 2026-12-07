# monty-invoke

This isolated crate implements the public interface and canonical
REQ-MINV-0001..0005 at spec commit
`d29260a26d90b1899b842579b3e3aaac07907255`. It is async-only. The old
workspace and application wiring are untouched; the same draft PR remains a
reviewable implementation base, not a merge or a release claim.

Public items are `MontyInvoker`, `HostCtx` and `HostFn`. Monty 1.6.0 executes
the source; its final expression is the result. Each configured invoker owns a
SHA-256 bytecode cache, including failed compilations. Worker handles share that
configured state internally; different invokers never share caches. Every call
clones the compiled `MontyRun` and starts a fresh heap. JSON conversion is
adapted from sc-cron at `f7712de`; no sc-cron code is linked.

## Record coverage

| Record | Implementation and tests |
| --- | --- |
| REQ-MINV-0001 | Dynamic `Invoker` execution; input arithmetic and ordered list output; non-list `item: 0`; non-dictionary item position; exact 65,536-byte JSON cap and one-byte/escaped-output refusals; script exception text; private runtime-boundary panic with the `runtime panic:` prefix; capped UTF-8 messages. |
| REQ-MINV-0002 | SHA-256 cache per configured instance; 100 same-source calls compile once, a second invoker compiles independently, failed source is cached, a global assigned by the first call is absent in the second call's fresh heap. |
| REQ-MINV-0003 | Registered echo receives one JSON value and `HostCtx`; env and exact call-start-plus-timeout deadline are checked through two host resumes; unknown `rm` is refused and named. |
| REQ-MINV-0004 | The adapter captures call start before cloning/spawn waiting. Monty `ResourceLimits` receives the job timeout; the remaining original deadline is applied after preparation and before host resumes. An actual infinite-loop invocation at 1 ms returns `TimedOut`; a direct, precompiled infinite-loop engine call with a zero turn budget requires the `turn time limit exceeded` VM exception, while a real host-calling loop fires its context's cancel token and returns `Cancelled`. A controlled old start proves waiting does not restart the deadline. |
| REQ-MINV-0005 | Actual all-feature normal/build/dev dependency-tree inspection shows no sc-cron. |

The deadline is computed once from the call start. Compile work, blocking-pool
waiting and host execution do not reset it. `HostCtx` carries that same deadline
and cancel token, not a new budget. The async adapter awaits its interpreter
worker; it does not report cancellation by selecting away from a running worker.
Private deadline-injection and panic-boundary helpers are crate-private, with
no public test feature or seam.

Tests use explicit input states and host callbacks, with no sleeps, timing
races, elapsed-time assertions or load-dependent success thresholds. The one
1 ms real-interpreter timeout is the canonical REQ-MINV-0004 acceptance case;
it asserts only the typed result, never how long the call took. Because that
public call can expire while waiting for its blocking worker, a separate direct
engine test precompiles the infinite loop, gives the call a 1,800-second
failure-only guard, sets Monty's turn budget to zero, and requires the specific
`turn time limit exceeded` exception. That proves the real VM timeout path,
independently of queue/precheck expiry, without elapsed assertions.

## Deliberate record scope

REQ-MINV-0002 requires a fresh heap, not warm interpreter reuse.
REQ-MINV-0004 explicitly takes cancellation at the next host function call;
pure computation is bounded by the interpreter time limit. Synchronous host
functions are cooperative, as required by REQ-MINV-0003: a host that blocks or
starts a process must honour `HostCtx.deadline` and `HostCtx.cancel` itself.
These are the recorded design, not missing implementation claims.

Monty documents that allocator-backed memory limits additionally require the
executable to install and arm monty-alloc. REQ-MINV-0001..0005 do not require a
library-owned global allocator. No unrequested allocator or cache policy is
introduced. Cache entries live for the configured invoker's lifetime, matching
REQ-MINV-0002's compile-once requirement.
