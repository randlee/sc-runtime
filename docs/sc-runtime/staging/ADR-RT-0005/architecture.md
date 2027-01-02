# Decision: Await application cleanup before releasing runtime ownership

**Status:** Active  
**Version:** 1.5.1
**Created:** 2026-09-19  
**Last Updated:** 2027-01-01
**Owner:** Rand Lee  
**Decision Date:** 2026-10-30  

---

## ADR-RT-0005: Await application cleanup before releasing runtime ownership

**Status:** Active  

### Related Documents

Amends ADR-RT-0001 and ADR-RT-0002.
Source: B18 corrective lifecycle integration; preserves the existing startup
contract and application-owned workers/logger.

**Requirements:**

- [NFR-RT-0001](../../requirements.md)
- [REQ-RT-0001](../REQ-RT-0001/requirements.md)
- [REQ-RT-0002](../REQ-RT-0002/requirements.md)
- [REQ-RT-0005](../REQ-RT-0005/requirements.md)
- [REQ-RT-0006](../REQ-RT-0006/requirements.md)
- [REQ-RT-0009](../REQ-RT-0009/requirements.md)
- [REQ-RT-0029](../REQ-RT-0029/requirements.md)

**Architecture Decisions:**

- [ADR-RT-0001](../ADR-RT-0001/architecture.md)
- [ADR-RT-0002](../ADR-RT-0002/architecture.md)
- [ADR-RT-0003](../../architecture.md)

### Context

An application can start a background worker from its existing stores closure
after the runtime acquires `daemon.lock`. Releasing that lock when HTTP serving
stops, before the application joins its worker, permits a replacement daemon to
start overlapping work. The SDK must provide a general cleanup boundary without
importing cron or choosing application policy.

The forces are: the instance lock is the only guard against two daemons
working on one instance root; ADR-RT-0001 keeps the builder an assembly point
with no callbacks, registry or lifecycle hooks; and worker drain/join and
logger shutdown are application policy that the SDK must not own.

### Decision

1. The ready-state `DaemonBuilder` adds `run_with_cleanup(cleanup)`, with
   `FCleanup: FnOnce() -> Cleanup` and `Cleanup: Future<Output = ()>`. It
   consumes the same ready builder as `run()`. Existing `run()` delegates with
   empty cleanup. No cleanup hook exists on earlier builder states; no startup
   hook, registry, JobContext, or new startup phase is introduced.

2. The existing startup order remains unchanged: take the loaded
   configuration, resolve instance/endpoint, register signal streams, acquire
   the singleton lock, invoke the application stores closure, then assemble
   and bind the existing router/MCP service. The cleanup extension does not
   inspect project `Stores` or wrap routes or services.

3. When awaited normally, cleanup runs exactly once after serving/listener
   disposal, including typed startup and serving failure paths. Unused
   startup closures are dropped before early-error cleanup, so cleanup may
   await ownership sent by a stores closure without an unused SDK-held sender
   keeping its channel alive.

4. Any acquired instance lock, the successful `Stores` owner, and the
   retained runtime logger remain alive through cleanup. Teardown order is
   application cleanup, retained `Stores`, instance lock, retained runtime
   logger, then return the original `sc_error::Error` or success. Cleanup
   returns unit and does not replace that primary result.

5. The application owns worker drain/join and concrete logger shutdown. The
   SDK has no cron dependency, logger wrapper, secret provider, or
   application policy. The application consumes concrete logger shutdown only
   after the runtime and cleanup return and their shared handles drop.

6. The caller must await the run future to completion. Dropping/canceling the
   future or panicking inside cleanup cannot promise asynchronous cleanup.
   Deadlines bound cooperative work; arbitrary native code or synchronous
   operations cannot be forcibly preempted. Ownership must be joined before
   claiming cleanup completion, even when a cooperative deadline was missed.

7. NFR-RT-0001's closed list of `DaemonBuilder` methods includes this existing cleanup
   terminal method and the bound-receipt alternative alongside run. All three
   are Ready-only alternatives through the same runner, as reconciled in
   ADR-RT-0001; no extra setter, registry, wrapper or callback engine is added.

8. Phase C fixture cleanup amendment: REQ-RT-0006's single
   `DaemonFixture::start_with(builder, cleanup)` reuses this production
   ownership sequence and common internal fixture runner; callers without
   cleanup pass an empty asynchronous closure. Preserve once-only cleanup,
   primary startup error, stores/logger/instance-lock lifetimes, endpoint
   ordering and physical fixture-thread join. REQ-RT-0005 additionally selects
   Windows Ctrl-Break with early registration/polling alongside Ctrl-C; Unix
   triggers remain unchanged. The fixture stops the daemon by cancelling the
   token it passed to the public `DaemonBuilder::shutdown_on` (REQ-RT-0009,
   REQ-RT-0029). No alternate lifecycle or public test-only shutdown trigger
   is introduced.

9. The Phase C production bound-endpoint callback delegates through this same
   runner and preserves the existing transport port-zero ownership handshake.
   One actual Endpoint callback while the listener is retained supports
   isolated real-signal test IPC; it is not a health signal. No
   reserve/drop/rebind helper, retry/sleep workaround, new transport API or
   alternate lifecycle is introduced.

### Rationale

Holding the instance lock, the `Stores` owner and the runtime logger until
application cleanup returns means a replacement daemon cannot acquire
`daemon.lock` while the previous application is still joining a worker it
started from the stores closure, so the two never run overlapping work. A
single cleanup future on the Ready state is the smallest general boundary that
gives this guarantee: the SDK only awaits it, and drain/join and logger
shutdown stay with the application, so the SDK imports no cron and chooses no
application policy. Delegating `run()` and the fixture and bound-endpoint
paths through the same runner keeps one ownership sequence instead of
several lifecycles.

### Consequences

This explicitly amends ADR-RT-0001's no-callback restriction only for the
additive ready-state cleanup boundary and ADR-RT-0002's lifetime-of-the-process
wording: on an awaited run, the instance lock is retained through cleanup and
released before that run returns, after the successful stores owner is dropped.
Other startup and builder decisions remain in force. ADR-RT-0003's project
`Stores`/router/service pass-through is unchanged. The original typed errors and
application-owned observability lifecycle remain unchanged.

**Positive:**

- A replacement daemon is rejected until the previous run's cleanup returns, so application workers started from the stores closure never overlap across daemons.
- Existing `run()` callers are unaffected: it delegates with empty cleanup and the startup order is unchanged.
- The SDK gains no cron dependency, logger wrapper, registry or startup hook.

**Negative:**

- A replacement daemon waits longer to start, because the lock is now held through application cleanup instead of being released when serving stops.
- Cleanup is only promised when the caller awaits the run future: dropping or canceling it, or panicking inside cleanup, skips the guarantee.
- Deadlines bound only cooperative work; native or synchronous code inside cleanup cannot be preempted, so a stuck cleanup holds the lock.
- The builder surface grows beyond `run()` and ADR-RT-0001's no-callback rule now carries an exception.

### Alternatives Considered

#### Alternative 1: Release the lock when HTTP serving stops

**Description:**

Keep the previous behaviour: release `daemon.lock` as soon as serving and the listener stop, and let the application join its workers afterwards.

**Why Rejected:**

Releasing the lock before the application joins its worker permits a replacement daemon to start overlapping work.

#### Alternative 2: The SDK drains application workers itself

**Description:**

Have sc-runtime own worker drain/join, for example by integrating cron or wrapping the logger and stores.

**Why Rejected:**

The SDK must provide a general cleanup boundary without importing cron or choosing application policy; worker drain/join and concrete logger shutdown are application-owned.

#### Alternative 3: A general hook, registry or callback engine on the builder

**Description:**

Add cleanup or startup hooks on earlier builder states, a registry, a JobContext, a new startup phase, or a general callback mechanism.

**Why Rejected:**

ADR-RT-0001 keeps the builder an assembly point with no hooks or registry; only the additive ready-state cleanup boundary is admitted, and nothing beyond it is needed to keep ownership until cleanup returns.

#### Alternative 4: Reserve/drop/rebind or retry/sleep for the bound endpoint

**Description:**

Reserve a port, drop it and rebind, or retry with sleeps, to report the bound endpoint to tests.

**Why Rejected:**

The bound-endpoint callback instead preserves the existing transport port-zero ownership handshake by reporting the actual Endpoint while the listener is retained, with no new transport API or alternate lifecycle.

### Implementation

Enforced by: the runtime lifecycle regressions in
`crates/sc-runtime/src/tests/lifecycle.rs`, including retained successful
stores/lock/logger during cleanup, replacement-daemon rejection until cleanup
returns, and early unused-closure disposal; the generated production composition
and cron worker/store ownership regressions. REQ-RT-0001 (requirements.md),
REQ-RT-0002 (requirements.md), and REQ-RT-0005 (requirements.md) retain their
startup, singleton, and graceful-shutdown obligations.

---

## Runtime error inventory

`RuntimeError` is not generic. Public signatures contain no `Box<dyn Error>`.
There is no `AppName` variant and no `APP.INVALID_NAME` row. `run` does not
construct `sc_transport::AppName`. Amended 2026-12-27 (owner, phase-m,
ANC-002; ruling pyr R1): `RuntimeError` is the enum generated by
`sc_error::error_codes!`, `run` returns `sc_error::Error`, and a failure is
read with `RuntimeError::of`; `kind()`, `RuntimeErrorKind` and the text
accessors are removed. Each error's message and hint come from its code, and
`source()` is the underlying I/O, transport or stores-closure error when
present. `StoresFailed` has the stores closure's `sc_error::Error` as its
source (REQ-RT-0033). The other variants are filled by this crate. Amended
2026-12-27 (phase-m decision D13): the `HostEntryInvalid`, `HostRejected`,
`RequestTimeout` and `DrainTimeout` rows complete the variant table of
REQ-RT-0007.

| `RuntimeError` variant | Failure mode | Stable code | Cause | Hint |
|---|---|---|---|---|
| `LockHeld` | another daemon holds `<instance-root>/daemon.lock`; stores did not run | `RUNTIME.LOCK_HELD` | optional `String` from the lock call | stop the other daemon for this instance root, or choose a different instance root |
| `StoresFailed` | the stores closure returned this value; routes and bind did not run | `RUNTIME.STORES_FAILED` | the stores closure's `sc_error::Error`, as the source | the hints of that source error |
| `InstanceFailed` | the instance root could not be prepared or `daemon.lock` could not be opened, and this is not lock contention | `RUNTIME.INSTANCE_FAILED` | `String` from the resolver or the I/O error | pass a directory the process can create as `TransportConfig::instance_root` |
| `EndpointFailed` | endpoint resolution failed; no listener was bound | `RUNTIME.ENDPOINT_FAILED` | `String` from the resolver | use `uds:<path>` or `tcp:<socket-addr>`, or set `TransportConfig::tcp_port` when the platform default needs a port |
| `BindFailed` | `sc-transport` could not bind the listener | `RUNTIME.BIND_FAILED` | `String` from the bind error | leave a live endpoint in place, or choose an address that is free |
| `ServeFailed` | signal registration or serving failed, a fixture lifecycle failed | `RUNTIME.SERVE_FAILED` | `String` from the serve error | read the cause and start the daemon again |
| `RouteConflict` | the project router already defines `GET /health`, `GET /openapi.json`, `GET /metrics`, or `/mcp` | `RUNTIME.ROUTE_CONFLICT` | the reserved path that collided | remove the reserved path from the project router |
| `UiDirRelative` | `DaemonConfig.ui_dir` is a relative path; nothing was bound | `RUNTIME.UI_DIR_RELATIVE` | the path as given | give an absolute path; the composition root resolves it against its config file |
| `HostEntryInvalid` | an entry of `DaemonConfig.allowed_hosts` cannot be parsed; nothing was bound (ADR-RT-0006) | `RUNTIME.HOST_ENTRY_INVALID` | the entry as given | give each allowed host as `host` or `host:port` |
| `HostRejected` | the router rejects a request whose `Host` matches no allowed entry; class `INVALID_INPUT`; not returned by `run` (REQ-RT-0011) | `RUNTIME.HOST_REJECTED` | the `Host` value received | send the request to an allowed host, or add the host to `DaemonConfig.allowed_hosts` |
| `RequestTimeout` | the router answers a handler that ran longer than `sc_transport::HANDLER_TIMEOUT`; class `UNAVAILABLE`; not returned by `run` (REQ-RT-0027) | `RUNTIME.REQUEST_TIMEOUT` | none | retry the request later, or make the operation finish within the handler timeout |
| `DrainTimeout` | `run` answers an in-flight handler when the drain bound expires; class `UNAVAILABLE`; not returned by `run` (REQ-RT-0027) | `RUNTIME.DRAIN_TIMEOUT` | none | retry the request once a daemon is running again |

The private shutdown-deadline test hook stays behind `cfg(test)` so tests can
control expiry without adding an always-on production receiver and branches.
This follows the Phase F owner ruling recorded in
`~/.config/atm/share/run/rulings-hexide-e6c6c61.md` (sc-runtime F13).

Amended 2026-12-27 (phase-m, version 1.5.0, decision D54: the `ServeFailed` row no longer lists graceful-drain backstop expiry; after drain expiry `run` returns `Ok(())`).
