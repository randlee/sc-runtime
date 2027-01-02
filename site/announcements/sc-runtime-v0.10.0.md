# sc-runtime v0.10.0 — AI That Stays Off Until You Ask For It

**Released:** January 1, 2027 · **Tag:** `v0.10.0` · **Previous:** `v0.9.0` (December 28, 2026)

**Install:**
`cargo add sc-runtime@0.10.0` (the whole SDK, including the new `sc-ai`, publishes in lockstep at 0.10.0) ·
`pip install --upgrade sc-config-py` (Python ≥3.11, PyPI at 0.10.0) ·
`npm install @synaptic-canvas/runtime-ui@0.10.0` ·
`cargo generate --path template` from the tag, or the [GitHub release](https://github.com/randlee/sc-runtime/releases/tag/v0.10.0) artifacts

[README](https://github.com/randlee/sc-runtime/blob/develop/README.md) · [CHANGELOG](https://github.com/randlee/sc-runtime/blob/develop/CHANGELOG.md) · [Upgrade guide (phase N)](https://github.com/randlee/sc-runtime/blob/develop/docs/upgrade/phase-n.md) · [sc-ai composition example](https://github.com/randlee/sc-runtime/blob/develop/crates/sc-ai/README.md) · [Release v0.10.0](https://github.com/randlee/sc-runtime/releases/tag/v0.10.0)

> 0.10.0 adds a chat backend to the scaffolding framework, and the first thing
> to say about it is what it does when you do not want one: the generator's new
> `ai` answer defaults to off, and an app generated without it has no AI
> operations, no AI routes, no AI migrations, no profile configuration and no
> `sc-ai` or UI dependency in its tree. The second thing to say is that a job's
> environment is now a decision you make per job — `env_source`, `env_passthrough`
> and `env` — instead of whatever the parent process happened to export. A
> working directory alone never loads `.env`. One break rides along: `CronApp::env`
> is gone, replaced by fields on the schedule itself rather than absorbed into
> the trait.

---

## Rust Product Developer

**As a Rust product developer, I want an AI session surface — turns, approvals, replay — that runs on the storage I already opened, so that adding a chat backend to my tool is composition rather than a second application.**

`sc-ai` is a new crate and it is deliberately small in what it owns: it opens no database and launches no process of its own. You apply `SQLITE_SCHEMA`, `POSTGRES_SCHEMA` or `MYSQL_SCHEMA` to the store you already have, hand `Ai::new` that store plus a profile map, an adapter registry, an environment-source registry and an `AiHost`, then register the operations with `sc_ai::register(&mut ops, Surfaces::ALL, ai)`. Sessions, turns, approvals and replay all write through your existing `sc-storage` writer, so there is one durability story in the process instead of two.

Two adapters ship. The Codex adapter drives `codex app-server` through `sc-invoke`'s session mode and needs an authenticated installation reachable from an absolute existing `workspace` or `launch.cwd`; you can hand it credentials through the profile's `launch.env_passthrough` or a registered environment source rather than teaching the daemon about tokens. The Ollama adapter is behind the optional `ollama` Cargo feature, defaults to `http://127.0.0.1:11434`, serves several model profiles from one instance, and distinguishes a missing model (`AI.MODEL_MISSING`) from an unreachable server using the native `/api/show` endpoint.

The semantics are the part worth reading before you build on it. `create` and `send` deduplicate matching request IDs and reject a changed payload with `AI.CONFLICT`, so a retried request cannot fork a session. A user message commits before the backend is dispatched, and a caller that disconnects does not cancel accepted work. A decision needs the session's token and refers to one backend approval; the reservation commits before forwarding, so a crash cannot resend it. An unfinished run or pending approval becomes Unknown on recovery and further messages to that session are refused until reconciliation — recovery never redispatches stored work. `events_after` replays committed events from a cursor you keep for the next page, and `stop` closes the active response and keeps committed partial text without claiming the remote server stopped inferring.

## Plugin Author (module/transport consumer)

**As a plugin author, I want the AI layer to be a crate I opt into with a feature flag, so that depending on the runtime does not silently add a chat client, an HTTP backend and a migration set to my binary.**

`sc-ai` is a separate crate with a separate dependency story: the default build omits `OllamaAdapter` and its HTTP client entirely, and `sc-ai` itself constructs no database handle and spawns no process — the adapter you register does the launching. If your component takes `sc-transport` or `sc-config` alone, nothing in this release changes what you compile; if it takes the runtime, AI stays absent until you build `Ai` and register its operations.

The one graph-wide change is a derive requirement. Types used in `Envelope<T>` must now derive `schemars::JsonSchema` as well as `utoipa::ToSchema`, because the envelope is described to more than one consumer and the schema description is generated rather than hand-maintained. That is a one-line fix per type and a compile error if you miss one, which is the failure mode you want.

The environment surface is shared rather than AI-specific, and it is usable from a plugin: implement `EnvSource`, register it with `Invokers::env_sources_mut()`, and set a per-kind default with `EnvSources::set_default`. Resolution is ordered and case-insensitive — source values, then `env_passthrough` names that exist in the daemon process, then the job's `env` map, then the caller's `Env` — so a caller can always override a job-level default without touching configuration. `JobEnv` redacts itself in `Debug`, but serialization retains the values: do not log a job spec and assume the secrets were masked.

## Template / CI Integrator

**As a team lead starting a new SC tool, I want AI to be a generation answer with the rest of the scaffold, and a `doctor` command I can run in CI, so that the first commit either has the feature switched on end to end or carries none of its surface, and misconfiguration is a machine-readable finding instead of a support thread.**

The wizard now asks `ai`. Omit it or set `false` and the generated output is unchanged: no AI operations or routes, no AI migrations, no profile configuration, no `sc-ai`, no Nuxt UI dependency — though you may still see AI names inside disabled Rust blocks and in tests that assert route absence, which is what keeps the two generations one template. Set `true` and you must also choose a real database — `db: "none"` with AI enabled is rejected — and the generator produces the store migration (`0002_ai.sql`), the daemon and CLI features, the API request types, the operation bindings and the event route, with a combined SQLite/remote layout as an option. The worked example is `wizard/fixtures/sqlite-ai.json`: `just new ../widget-ai --var-file wizard/fixtures/sqlite-ai.json`. For an existing app, generate a sibling with the same answers and only `ai` flipped, then review the diff rather than porting it blind; the upgrade guide lists the five places to carry over.

Generated apps expose `doctor` even with AI off. `system.doctor` is a normal operation, findings name profile and configuration problems, the CLI's comma-separated `--skip` combines with `doctor.skip_checks` in `config/default.json`, and `ai.skip_checks` has moved to `doctor.skip_checks`. For a custom application you register checks on `sc_command::Doctors`, call `add_to` on the operation registry, and share the registry with the runtime via `.doctors(...)`; pass the MCP service's own session manager to `.mcp_sessions(...)` if you want verified session counts in findings.

Two release-engineering facts to carry into your pipeline. First, **benchmarks were skipped for 0.10.0 only** — an owner ruling, because the benchmark host was busy — so the `benchmark-pass` preflight was removed for this cut and restored immediately after publishing; the last measured release remains 0.9.0 at `benchmark-v0.9.0`. Second, if you serve AI over HTTP, operation and event-stream requests are accepted only for a `Host` in `daemon.allowed_hosts`: a rejected Host gets HTTP 400 with `RUNTIME.HOST_REJECTED`, and when a browser sends `Origin` it must match the allowed Host or the request gets HTTP 400 with `INPUT.INVALID`. Native CLI requests may omit `Origin`. Reconnects prefer `Last-Event-ID` over `?cursor`, and with neither, replay starts after sequence 0. The generated UI pins Vue 3.5.48, Vite 6.4.6, Playwright 1.66.1 and Nuxt UI 4.13.3 — keep them aligned when you upgrade the AI panel.

## Observability Consumer

**Skipped for this release.** No new logging or telemetry surface lands in 0.10.0: the runtime still consumes `sc-observability-types` 1.5.0, and the optional `sc-observability-otel` path remains an open commitment with the same "on means on, off carries no exporter" requirement as before. The AI adapters reuse the existing job kinds and logs rather than adding a telemetry channel of their own.

---

## Version and availability

Fourteen crates publish at 0.10.0 in lockstep — `sc-config`, `sc-transport`, `sc-command`, `sc-runtime`, `sc-record-attr`, `sc-storage`, `sc-runtime-db-sqlite`, `sc-runtime-db-sqlx`, `sc-invoke`, `monty-invoke`, `sc-cron`, `sc-runtime-desktop`, `sc-script` and the new `sc-ai` — with `sc-config-py` 0.10.0 on PyPI, `@synaptic-canvas/runtime-ui` 0.10.0 on npm, and build artifacts on the GitHub release.

### Upgrading

Coming from 0.9.0, the compile errors are the guide: remove `CronApp::env` from your implementation and keep `on_result`; add `env: sc_invoke::JobEnv::default()`, `env_source: None` and `env_passthrough: Vec::new()` to Rust `NewSchedule` and `Schedule` literals to keep the old no-source behaviour for rows already saved; read `ScheduleView.env_names`, `env_source` and `env_passthrough` instead of expecting saved values in list output. Move AI check skips to `doctor.skip_checks`. If you are coming from 0.8, apply the [0.9.0 migration](https://github.com/randlee/sc-runtime/blob/develop/docs/upgrade/0.9.0.md) first — it is the breaking error-contract release, and 0.10.0 assumes it.

> Personas with no work in this release are named rather than omitted: the Observability Consumer gains no logging or telemetry change, and the Fleet operator / SRE still has no deployment surface here — daemon supervision and collector rollout remain sc-observability's and scterm's story. The release is carried by the Rust Product Developer and Template / CI Integrator sections, with the Plugin Author section covering the opt-in boundary and the shared environment surface.
