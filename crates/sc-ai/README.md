# sc-ai

AI sessions, turns, approvals and replay use the application's existing
`sc-storage` writer. Apply `SQLITE_SCHEMA`, `POSTGRES_SCHEMA` or `MYSQL_SCHEMA`
before constructing `Ai`. The crate opens no database and launches no process
outside the backend adapter; Codex adapters use `sc-invoke` session mode.

Profiles require a registered backend name. Optional launch settings live in
`sc_invoke::LaunchSpec`; its environment values and arguments are redacted in
Debug. Register named environment sources before constructing `Ai`.

```no_run
use std::{collections::BTreeMap, sync::Arc};
use sc_ai::{AdapterRegistry, Ai, AiHost, AiStore, Profile};
use sc_command::{Doctors, Ops, Surfaces};

async fn compose<S: AiStore>(
    store: S,
    profiles: BTreeMap<String, Profile>,
    adapters: AdapterRegistry,
    sources: sc_invoke::EnvSources,
    host: Arc<dyn AiHost>,
) -> Result<(), sc_error::Error> {
    let ai = Ai::new(store, profiles, adapters, sources, host).await?;
    let doctors = Doctors::default();
    ai.register_doctor(&doctors);
    let mut ops = Ops::<()>::new();
    sc_ai::register(&mut ops, Surfaces::ALL, ai)?;
    doctors.add_to(&mut ops)?;
    let _surfaces = ops.build()?;
    Ok(())
}
```

`create` and `send` deduplicate matching request ids and reject a changed
payload with `AI.CONFLICT`. A user message commits before backend dispatch.
Disconnecting a caller does not cancel accepted work. Replay committed events
with `events_after`, retaining its returned cursor for the next page.

Decisions require the session's token and refer to one backend approval.
A reservation commits before forwarding, so a crash cannot resend a decision.
Unfinished runs and pending approvals become Unknown on recovery; further
messages to that session are refused until reconciliation. Recovery never
redispatches stored work.

The `test-util` feature exposes `FixtureAdapter` for controlled tests. Its
results prove fixture behavior; real backend protocol and deployment tests
remain the responsibility of the corresponding adapter.

The application mounts `GET /ai/sessions/{session_id}/events` as a project
route and checks that Origin and Host match its own origin. The cursor is the
`Last-Event-ID` header, falling back to `?cursor=` and then zero. Each event
is an SSE frame with `id` equal to its sequence, `event: ai.event`, and `data`
containing the Event JSON object with one added top-level `version` field equal
to `EVENT_VERSION`; there is no envelope. Clients reconnect with their last event id. The event stream ends on runtime drain.
