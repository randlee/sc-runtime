# sc-ai wave-1 `ai-core` design (scratch)

Every public item and the anchor (ANC-nnn) or decision (Dn) it serves. Scope is
the `ai-core` track of plan/phase-n; Ollama, Codex and SSE are later tracks.
Not built in this scratch: `send`, `stop`, `decide` bodies (typed `AI.NOT_BUILT`),
the run dispatcher, event commit with projection, recovery.

## Features

- `server` (default): `register`, and `JsonSchema`/`ToSchema` derives on wire
  types. Needed by `sc_command::Ops`. Without it the crate has only rows, adapter
  trait and service (ANC-016: keeps the always-present surface small).

## Modules and items

| Item | Anchor / decision |
|---|---|
| `error::AiError` + constructors `backend_unavailable`, `model_missing`, `codex_unauthenticated`, `workspace_refused`, `outcome_unknown` | ANC-002, ANC-005, ANC-009 (named in the track) |
| `profile_not_found`, `session_not_found`, `run_not_found`, `approval_not_found`, `no_backend`, `invalid_cursor` | ANC-002, ANC-021 |
| `run_active`, `request_conflict` | ANC-003 (turn serialization, request-ID reuse) |
| `approval_stale`, `decision_token_invalid` | ANC-006, PRD section 7 token |
| `sink_closed`, `not_built` | adapter contract; typed refusal where unbuilt |
| `model::{SessionId, RunId, ApprovalId}` | ANC-008 stable public ids, native ids private |
| `model::RequestId` | ANC-003 idempotency |
| `model::DecisionToken` (Debug redacted) | ANC-006, PRD section 7 |
| `model::BackendKind` (Ollama, Codex, Fixture) | ANC-002 |
| `model::Capabilities` | PRD section 7 adapter contract |
| `model::{RunState, ApprovalKind, ApprovalState, Decision, EventKind, Role, Message}`, `EVENT_VERSION` | ANC-003, 006, 007, 008, 009 |
| `model::{CreateRequest, SessionSnapshot, RunView, ApprovalView}` | ANC-002, ANC-008 |
| `model::{SendRequest, SendResponse, StopRequest, StopResponse, DecideRequest, DecideResponse}` | ANC-003, 006, 007 |
| `model::{EventsAfterRequest, EventsPage, EventView}` | ANC-021 paged replay |
| `store::{Session, Run, Event, Approval}` (`StorageRow`) | ANC-012; ANC-020 any backend |
| `store::AiStore` | ANC-012, ANC-020 (one bound for all four rows) |
| `profile::{Profile, ProfileSet, EnvSourceName, SecretString}` | ANC-002, 013, 017, D3 |
| `adapter::{AiAdapter, AiSessionHandle, SessionBinding, Opened, RunStart, BackendEvent, RunOutcome, ApprovalResolution, EventSink, EventStream, event_channel}` | ANC-004, 005, 006, 007, 009; PRD section 7 |
| `fixture::FixtureAdapter` | ANC-003 tests, fixture mode |
| `ops::{Ai, AiHost, AdapterRegistry}` | ANC-003, 012 |
| `ops::{AI_CREATE, AI_SEND, AI_STOP, AI_DECIDE, AI_EVENTS_AFTER}`, `DEFAULT_PAGE`, `MAX_PAGE` | ANC-003, 021 |
| `ops::register` (feature `server`) | ANC-003 (HTTP, CLI, MCP via `Ops`) |

## Shape decisions made here

- Rows follow sc-cron: indexed columns plus a JSON `body`; generated integer keys
  overwrite the body id on decode. `Event` has composite key (session_id, seq).
- Time is unix milliseconds (`i64`), not `jiff`, so wire types need no schema shims.
- Adapter progress is a typed unbounded channel (`EventSink`), separate from command
  acknowledgements; the service batches text deltas before committing.
- `AiAdapter::capabilities()` is static so snapshots need no live open; `open` also
  returns capabilities per the PRD.
- `AiHost` supplies the clock and token source so tests are deterministic and
  the daemon uses a CSPRNG.
- `Profile` is `Deserialize` only (no `Serialize`) so secrets cannot be written back.

## Open questions

1. Is `backend` on `Profile` acceptable as its one non-optional field (it selects the
   adapter), or should a profile name map to backend elsewhere?
2. `ai.create` has no idempotency row: should `create` also dedupe by request id
   (needs a fifth row or a column on Session)?
3. Event commit and the dispatcher (per-session turn lock, admission, batching) are not
   in this surface; confirm they stay private to `Ai` and need no public item.
4. `env_passthrough` and `env` on `Profile` versus D3's map-plus-source model: is the
   profile map the "job's saved map" layer, with `env_source` choosing dotenv/config?
   Resolution lives in sc-invoke/sc-config (cfg-api), not here.
5. `SecretString` and `EnvSourceName` may belong in sc-invoke or sc-config once those
   tracks land; move before publishing to avoid duplicate types.
6. Public ids are `i64` generated keys (like sc-cron). Opaque strings would hide
   ordering; confirm the numeric ids are acceptable on the wire.
7. `server` is a default feature; ANC-016 may prefer default-off with the template
   enabling it.
8. The adapter trait sits in `adapter.rs`, not in the track's path list
   (`lib,error,model,store,ops,profile`); the plan paths need `adapter.rs` and
   `fixture.rs` added. Likewise the boundaries manifest, README and `docs/api/sc-ai.txt`
   are not part of this scratch.
9. `ai.stop` takes only a session id (acts on its active run); confirm no run id is needed.
10. Wire `EventView.data` is untyped JSON per `kind`; typed payload structs per kind
    are not defined yet.
