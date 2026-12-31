# Phase-n architect decisions

Format: D<n> — decision — source.

D1 — Panel uses Nuxt UI (ANC-022), floor `>=4.7.0` (first release with the IME composition guard; no upper bound per REQ-RUN-0002). Spike run-zbca (scratch/run-zbca 4cbd039): works under plain Vite and is daemon-served; +~535 kB (130 kB gzip) including router and a Vue bump. Nuxt UI, Tailwind and the router are loaded only by the AI panel entry point of `@synaptic-canvas/runtime-ui` and only in apps generated with `ai` (ANC-016). Tailwind preflight is off and the panel CSS loads only with the panel. The spike did not prove confinement: with preflight off, @nuxt/ui still emits global base rules, theme variables and utilities. Confinement is therefore an acceptance check on the wave-2 panel bead: a non-panel page's computed styles are unchanged after the panel opens. Native IME and the exact minimum stay unverified: wave-2 Playwright covers composition input. npm audit 19→22 is triaged in the wave-2 panel bead. Source: run-zbca findings; pyr, 2026-12-30.

D2 — REOPENED 2026-12-31 (Rand: overhead on cron and fast/Monty hooks; opt-in or layered). Owner decision bead pending; text below is NOT in force. `.env` support is folder-based, one rule for sc-invoke, cron and sc-ai. Rand, 2026-12-31: ".env files are based on a folder. if we are launching cli it must have a cwd set. we can also use the cwd + .env consistently w/ cron and sc-invoke." Rule: when a job's `cwd` is set and `<cwd>/.env` exists, sc-invoke reads it on every run (dotenv format, `dotenvy`, minimum version only). No path field. Precedence, later wins: `.env` < `env_passthrough` names < caller Env. A missing `.env` is not an error; an unreadable or malformed one fails the run with a typed sc-invoke error and the child is not started. Values never appear in logs or errors, only names. Session mode (CLI and agent launches) requires `cwd`; one-shot jobs keep `cwd` optional. Cron and sc-ai inherit it because their jobs and profiles run through the sc-invoke spec. Automatic loading changes behaviour for existing jobs whose cwd holds a `.env`: the upgrade guide states it. Public API decision run-phase-n.1 approved by Rand 2026-12-31 ("in general, your planning looks good and I am in agreement"). Source: pyr.

D3 — Env sources (replaces D2; Rand 2026-12-31, "The rest of what you listed above i am in agreement in"). Three invoke kinds: monty-invoke, sc-invoke one-shot (time-limited), sc-invoke long-running. An app registers named env sources (several of a kind allowed, built-in or custom); each source has a default option and a job may override it. Options: map (empty map = today's fast path), map+dotenv, map+config. Precedence, later wins: dotenv or config for the job cwd (cached) < env_passthrough names < job's saved map < caller Env. Job saves its cwd and map with its definition. dotenv lives in sc-config as a DotEnvSource layer feeding the env layer (sources.rs:146-152); sc-config gains a per-directory cache with modification-time check and re-read on change, and resolution of the layers for a given directory. sc-config public-API change: approved with this design. Open details: grill session with Rand, D4+.

D4 — Env-source details (Rand grill answers, 2026-12-31). (1) Options nest: map ⊂ map+dotenv ⊂ map+config. (2) Config injects only a declared `env` table of string keys and values. (3) env_passthrough beats .env; PATH changes go in the job map. (4) .env substitution only from names earlier in the same file. (5) Cache staleness by modification time, size and file identity over every candidate file, absent ones included; reads are atomic (a caller sees the old or the new file, never a mix); same-second races accepted. (6) One process-wide cache keyed by directory, default TTL 60 minutes and a configurable entry limit (many teams per daemon, <10 active); cache time is outside the hook time budget. (7) Long-running sessions read env once at spawn. (8) cwd absolute; a missing folder fails registration; a folder removed later is a typed error, logged and returned; unavoidable panics caught. (9) A job defined at repo level (cwd in a repo) may use dotenv and config, including from remote callers; jobs defined at global user level get map only. (10) Map values redacted in list/get; secrets guidance is consumer documentation. (11) Failures reach the existing CronApp::on_result (crates/sc-cron/src/lib.rs:126,338), the notification point. (12) A job naming an unregistered source fails each run with a typed error, surfaces in doctor, stops nothing else. (13) Monty receives the merged map read-only, any option. (14) Names keep case; higher layer wins on a case-only clash; Windows CI test.

D5 — Doctor (Rand 2026-12-31: "add doctor. design sounds solid. one item you didn't mention was consumer ability to register new doctor trait sources to daemon."). A `Doctor` check trait (name; async check() -> findings ok|warn|error with message and hint) and an open registry in sc-command, exposed as one `doctor` operation on HTTP and MCP; checks run in the daemon (ADR-RUN-0003). The registry is public: consumers register their own checks in daemon composition through the same call the subsystems use; built-in checks get no privileged path. sc-cron, sc-config and sc-ai each register their own checks. Template: editable CLI `doctor` subcommand, a config skip list, and one example consumer check showing registration. Public-API change approved with this decision.
D5a — Doctor checks shipped (Rand 2026-12-31): (a) each database adapter: SQLite (writer thread alive, file readable and writable) and sqlx Postgres/MySQL (can connect, pool not exhausted); (b) HTTP: listener bound and serving, reported by sc-runtime; (c) MCP: endpoint mounted and connected-client count. Whether rmcp's session manager exposes a session count is unverified; if it does not, sc-runtime counts sessions itself in its MCP mount.

D6 — Where env sources live (pyr, planning, 2026-12-31). The `EnvSource` trait and named registry are in sc-invoke, the lowest crate used by sc-cron, monty-invoke and sc-ai. sc-config cannot depend on sc-invoke (its boundary forbids it) and sc-cron must not depend on sc-config (layers.md), so the dotenv and config sources are small adapters in the template's daemon composition: they call sc-config's DirectoryCache and return an Env. They are registered as the built-in sources and the consumer can edit them. Effect on waves: cron-env and ai-core depend on invoke-env, not on the sc-config tracks; only template-ai depends on cfg-api. Design detail confirmed or revised by run-phase-n.6.

D7 — sc-ai design answers (pyr, design scratch/phase-n-sc-ai 4cc1e74). (1) Profile.backend stays the one required field; ANC-017 makes args and env optional, not the backend. (2) ai.create takes a request id and dedupes like send (AI-03). (3) Event commit, turn lock, admission and delta batching stay private to Ai. (4) Profile names an sc-invoke EnvSource and carries a map and env_passthrough; no env types of its own (D6). (5) EnvSourceName moves to sc-invoke; SecretString stays private to sc-ai. (6) i64 ids on the wire are accepted; the decision token, not id secrecy, guards decisions. (7) `server` stays a default feature: an app generated without ai has no sc-ai dependency at all (ANC-016). (8) ai-core paths add adapter.rs and fixture.rs. (9) ai.stop takes the session id; a session has at most one active run. (10) Event payloads are a typed enum per kind, not untyped JSON.

D8 — Triage of the hexide review of scratch/phase-n-sc-ai 4cc1e74 (aggressive, 17 findings, ~217 lines removable). Accepted, applied in ai-core: A-1 Profile embeds the sc-invoke launch fragment (executable, args, cwd, env source, passthrough, map); SecretString and EnvSourceName leave sc-ai (D6, D7.5). A-2 drop Opened.capabilities. A-3 events_after returns Event directly with version on EventsPage; ApprovalView/RunView kept only to hide native_request and payload_digest. B-1 backend required, no Default. B-2 FixtureAdapter behind a `test-util` feature. B-3 bounded EventSink with typed AI.BACKPRESSURE; MAX_TEXT_BYTES check in ops. B-4 one row-codec helper, columns not repeated in the body (move to sc-storage if sc-cron shares it). B-6 no stub ops and no AI.NOT_BUILT: send, stop and decide ship with bodies driven by the fixture adapter in wave 1. B-7 drop the `server` feature (reverses D7.7). B-8 drop ProfileSet. B-9 Approval.state indexed column. B-10 private id fields, explicit re-exports. C-1 open BackendName keyed in AdapterRegistry; BackendKind deleted. C-2 ai-core paths, Cargo and boundary edges updated. C-3 template-ai acceptance: a project generated without ai has no sc-ai in Cargo.lock and no ai routes or OpenAPI paths. Declined: B-5 deletion — D7.2 stands, create dedupes by request id (a dropped create response retried must not make a second session; same rule as AI-03 send).

D9 — Triage of the hexide review of scratch/phase-n-invoke af4fcb8 (aggressive, 12 findings). All accepted, with two corrections. A-1 env.rs: `EnvSource { name(); source(&Path) -> Result<Env, Error> }`, an `EnvSources` registry built like `Invokers` with a default per invoker kind; specs gain `source: Option<String>`; D2 wording removed. A-2 the per-job env callback is the named EnvSource (registered once, chosen by name, per Rand "set a callback once and users could use it"): EnvCallback and CronWithEnvironment deleted; NewSchedule/Schedule gain `source` and `env`, both serde(default). Correction to C-2: D4.12 holds both halves — Cron::add rejects an unregistered name, and an existing job naming a source no longer registered fails each run with a typed error that reaches on_result and doctor, other jobs unaffected. A-3 `JobEnv` newtype in sc-invoke for saved maps: stored in full, Debug and list/get show names only. A-4 EnvSource stays synchronous and may block; the invoker calls it through spawn_blocking only when a source is selected, so the fast path pays nothing. B-1/B-2 session mode is concrete: `Session` struct (take_stdin, next_line, wait, kill), `SessionExit`, `spawn_session(spec, env, cancel)`; no session traits or alias. B-3 ProcessSpec stays private; env_passthrough, env and source go on ProcessSpec and PythonSpec; phase_n_design.rs is not landed, its two tests move into the real test module. B-4 resolve_env returns Cow: borrowed caller map, no scan, when no source, passthrough or job map. B-5/C-3 Session owns the Tree and an event-driven supervisor selecting on cancel, child exit and a drop-notify channel, calling reap_killed; Drop without a runtime does start_kill plus a bounded blocking wait; deterministic cancel-reaps and drop-reaps tests (child blocked on stdin), Unix and Windows. Sessions have no implicit deadline, cancel only. C-1 tests for two named sources. D4.9 scope: a schedule carries `scope: repo|global` set by the defining caller; global schedules accept only the map (a named source is rejected at add). Correction: D4.8 cwd validation (absolute; missing folder fails add) lives in Cron::add and spawn_session.

D10 — Records rulings for run-phase-n.5 (pyr, 2026-12-31). (1) REQ-CFG-0047's no-cwd-mutation duty is REQ-CFG-0032: cite it, do not duplicate. (2) No dotenv exception to ADR-CFG-0001: an unreadable or non-UTF-8 `.env` uses the existing read code, a malformed line uses the existing CFG.PARSE code with path and line, never a value; the planned CFG.DOTENV_PARSE code is dropped. (3) Session per-line bound = MAX_OUTPUT_BYTES (65,536 bytes) per line; a longer line is a typed error ending the read, stderr keeps its 64 KiB capture. (4) IDs: REQ-INV-0020..0022 now cover Monty read-only merged map (D4.13), source dispatch only when selected via spawn_blocking (D9 A-4), and cache time outside the hook budget (D4.6); REQ-INV-0004 splits move to REQ-INV-0023..0025.

## D11 — Codex adapter design review triage (run-phase-n.7, d8c8e21)

I accepted all nine hexide-review findings. The ai-codex sprint (wave 3.1) builds from this decision, not from the scratch sketch.

- **A-1:** no `CodexConnector<S>`. `open` builds the spec from the profile launch fragment (D8 A-1) and calls `sc_invoke::spawn_session(spec, env, cancel)` directly. The adapter creates the cancel token per session and cancels it in `close`.
- **A-2:** no `DecisionGate` or `DecisionPermit`. Claim-then-dispatch stays in `Ai::decide`, which calls `AiSessionHandle::decide`. The adapter revalidates its private route (generation, thread, turn, supported choice) and returns a typed error. Generation never leaves the adapter.
- **A-3, B-2:** no public native traits. The adapter is one private actor that owns the Session and selects on `next_line` against a command channel. It sits behind `AiSessionHandle`.
- **B-1:** the parser emits `BackendEvent` through the D8 bounded sink. Only serverRequest/resolved correlation stays as a private enum. No `ToolResult` or `TerminalStatus`.
- **B-3:** recovery belongs to ai-core (REQ-AI-0022). The one Codex rule: a new child process is a new generation, and the adapter never answers an old request id.
- **B-4:** no `DispatchOutcome`. The ai-core sprint (wave 1.4) adds `Unknown` to `ApprovalState` for AI.OUTCOME_UNKNOWN (REQ-AI-0022).
- **B-5:** each open question gets the reviewer's recommended answer:
  - The claim, send boundary and outcome are written in the event's writer transaction. A claim with no recorded send becomes Unknown and is never resent.
  - `serverRequest/resolved` means "answered or cleared". The panel shows the decision as acknowledged only when `item/completed` confirms it, and otherwise as Expired or Unknown. Unsupported requests are refused with a JSON-RPC error and no approval card.
  - Pending approvals do not survive a restart. `thread/resume` is used only for later turns, and events are deduplicated by the committed sequence number.
  - cwd, argv and env come from the launch fragment plus the D6 EnvSource.
- **B-6:** the copied AgentSight function does not land. The wave-3 test drives a fake child through `spawn_session` with scripted JSON lines and asserts that the allocated request id is sent after the handshake. If any copied text ships, the MIT notice ships in the crate package.

## D12 — Records pass triage (sc-ai, template, UI slices)

- **(1) Nuxt UI:** an optional peer dependency (`peerDependenciesMeta.optional`) of `@synaptic-canvas/runtime-ui`, version >=4.7.0. The template adds it only when `ai` is set, so REQ-RUN-0716 and REQ-UI-0003 both hold. REQ-UI-0003 gains this statement.
- **(2) Shared types:** D8 B-7 stands. Every AI type lives in sc-ai, and an app built without ai has none. PRD §7 "only these exist" is a permission. A later desktop or MCP surface depends on sc-ai. ADR-AI-0001 is unchanged.
- **(3) Capabilities and profile discovery:** D8 A-2 stands, with no per-open capabilities. New REQ-AI-0032: a `profiles` op lists id, backend and static capabilities (stop, approvals). The panel's selector and controls read it (ANC-002).
- **(4) SecretString:** D8 A-1 supersedes D7.5. SecretString travels with the sc-invoke launch fragment, and redaction is enforced where it is rendered. REQ-AI-0011 cites D8 A-1.
- **(5) Recovery:** ai-core owns it (D11 B-3). REQ-AI-0022 gains two statements: approvals pending at restart become Unknown or Expired, and are never resent; and `ApprovalState::Unknown`. REQ-AI-0023's send block is an ai-core item. The plan moves the recovery item from ai-codex to ai-core.
- **(6) Error codes:** REQ-AI-0013 adds `AI.BACKPRESSURE` and `AI.CONFLICT`. REQ-AI-0004 and 0006 name `AI.CONFLICT`.
- **(7) Origin and Host on command routes (REQ-AI-0025):** a template-ai item.
- **(8) REQ-AI-0010:** adds env_passthrough names reaching the child (AI-13).
- **(9) REQ-AI-0006:** adds one active run across the Codex profile (PRD §3 default).
- **(10) REQ-AI-0016 acceptance:** adds repeated Stop, and Stop racing completion. Stop-to-terminal time is evidence in the docs-upgrade review package, not a record.
- **(11) REQ-AI-0017:** sessions are cancel-only (D9 B-5). The statement reads "launch, cancellation and reaping"; one-shot invokes keep their deadline. ANC-010 is unchanged. The ai-codex track adds the dependency-boundary check.
- **(12) Decision token:** generic per session, so it ships with `decide` in ai-core in wave 1, not in wave 3.
- **(13) New REQ-AI-0033 (D11):** a new child process is a new generation. The adapter never answers an old request id, and it refuses unsupported native requests with a JSON-RPC error and no card.
- **(14) New REQ-UI-0009:** the approval card shows pending, acknowledged, declined, Expired and Unknown. Acknowledged is shown only on confirmed completion.
- **(15) New REQ-UI-0010:** IME composition never sends early. The panel has visible focus and accessible names, and announces state changes and approval availability without reading streamed tokens.
- **(16) REQ-UI-0006:** reconnect restores the run state and pending approvals as a MUST (ANC-008).
- **(17) REQ-UI-0008:** narrow desktop width as well as mobile.
- **(18) REQ-RUN-0719:** the tested Nuxt UI version is recorded with the generation evidence, as a MUST.
- **(19) REQ-RUN-0716:** no chat UI package in the lock files, and only the shared types the template already ships.
- **(20) New REQ-RUN-0723:** the generated CLI has AI subcommands, and `--follow` polls `events_after` (ANC-021).
- **(21) New REQ-RUN-0724:**
  - the template's AI profile section is read through sc-config;
  - host CLI overrides win (with REQ-AI-0031);
  - generation rejects `ai` with `db = none` (ANC-020).
- **(22) New NFR-AI-0001 (AI-12):** while text streams at the Ollama fixture rate, the p99 latency of the app's own writes stays within 1.5x its idle p99 on the same host. Text deltas are batched before they are queued. The limit is set here, before the first run.
- **(23) Doctor (D5):** new REQ-AI-0034, an sc-ai doctor check reporting each profile's backend as reachable or not. The cron and config checks are judged in the sc-invoke/cron/config/command records pass.
- **(24) Owner item, non-blocking:** locked ANC-014's reading says "No env map is stored in the job row". D3 and D9 store the job map, as Rand directed on 2026-12-31 ("if map is saved w/ the job ..."). Rand re-locks the ANC-014 wording; the plan follows D3 and D9 meanwhile.

## D13 — Records pass triage (sc-invoke, sc-cron, sc-config, sc-command and doctor slice)

- **(1) REQ-INV-0004:** amended in place to v0.2.0. That supersedes D10(4)'s split, so REQ-INV-0023..0025 are free for reuse.
- **(2) Cron doctor check (D5, D4.12):** the run-failure and doctor duties move out of REQ-INV-0019, which keeps only the typed error sc-invoke returns, into a new REQ-CRON-0126. That record says sc-cron registers a doctor check listing each job whose source is unregistered or whose cwd is missing, and each run failure reaches `CronApp::on_result`. sc-cron already depends on sc-command. The check is built by a new wave-2 track, doctor-cron, after the doctor trait lands.
- **(3) Config doctor check:** sc-config cannot depend on sc-command. The template registers it: the config for the daemon cwd resolves without error. New REQ-RUN-0725, built in template-ai.
- **(4) Panics:** new REQ-INV-0023. A panic in a consumer `EnvSource::source` called through `spawn_blocking` becomes a typed run error and does not reach the runtime (D4.8).
- **(5) Absent passthrough names:** new REQ-INV-0024. An `env_passthrough` name absent from the daemon environment is skipped, not an error.
- **(6) Plan-only items, no record change:**
  - invoke-session: the caller resolves the env once with `resolve_env`, then calls `spawn_session(spec, env, cancel)` (REQ-INV-0014).
  - invoke-env:
    - the Windows case-clash test (REQ-INV-0018);
    - the deadline starts after source resolution (REQ-INV-0022);
    - monty-invoke reads the merged map (REQ-INV-0020).
  - template-ai:
    - the inclusion-chain test (REQ-INV-0017);
    - the declared env table (REQ-CFG-0051).
  - cron-env: a remote invocation of a repo job (REQ-CRON-0125).
  - cfg-dotenv: the substitution test (REQ-CFG-0046).
  - doctor: the configured skip list is an input (REQ-CMD-0028).
- **(7) CronApp::env:** removed (REQ-CRON-0109, D9 A-2). Cron's precedence is source < passthrough < job env. The D3 "caller Env" layer applies to direct invoke callers. REQ-CRON-0109's rationale cites REQ-INV-0018.
- **(8) REQ-CFG-0049:** sc-config does not hold process-global state. The statement becomes: `DirectoryCache` MUST be cloneable over shared state, so one instance serves every source in a process. The template holds that one instance. The TTL test injects a controlled clock; no wall clock.
- **(9) NFR-CFG-0010 and NFR-CFG-0011 conflict with PRD-ENG-5 ("not built, not forbidden").** This is the conflict pyr's role lists as #1. They are rewritten as built behaviour:
  - NFR-CFG-0010: "sc-config in this release MUST return configuration only when a caller requests it."
  - NFR-CFG-0011: "sc-config resolution and caching in this release MUST complete on the calling thread."
  - The MUST NOT statements are deleted. NFR-CFG-0003's "not forbidden" stands.
- **(10) REQ-RT-0046:** the statement gains its MUST.

## D14 — Records pass 2 triage (existing records against phase-n)

Where possible, a design choice removes the conflict instead of an ADR change. ADR amendments are written as Proposed, and Rand ratifies them. The phase does not wait for ratification.

### Design rulings

- **(1) Database health:** the database adapters expose a health probe as a method on their existing handle (SQLite: writer alive, file readable and writable; sqlx: connect, pool not exhausted). They add no crate-root export and no sc-command edge. The template wraps each probe as a `Doctor` check (REQ-RUN-0720). This amends REQ-DBSQ-0102 and REQ-DBSX-0008, and leaves REQ-DBSQ-0021, REQ-RUN-0005's database rows and ADR-RUN-0003 unchanged for the adapters.
- **(2) sc-runtime checks:** sc-runtime registers its HTTP and MCP checks internally during `run` through REQ-CMD-0027's call. It adds no public item, so NFR-RT-0001 holds.
- **(3) MCP check (REQ-RT-0046):** reports the endpoint as mounted, plus the connected-client count only when rmcp exposes it. Otherwise it reports the count as unavailable. sc-runtime keeps no session counter, so ADR-RT-0003 holds.
- **(4) FileStamp and the TTL clock:** crate-private test seams. `pub use` exports DotEnvSource, DirectoryCache and the new accessors only, so ADR-CFG-0004 holds.
- **(5) Generated CLI:** it does not depend on sc-ai. Its AI request and response shapes are plain structs and consts in the template's `api-types`, as for cron. D12(2) covers published crates; `api-types` is consumer code. This amends REQ-RUN-0723, and NFR-RUN-0001 holds.
- **(6) Cron add rejections (REQ-CRON-0121, 0123, 0125):** they return the sc-invoke `InvalidSpec` code as `sc_error::Error`, so REQ-CRON-0005 holds.
- **(7) REQ-INV-0020:** sc-invoke passes the merged map to every invoker, MontyInvoker included, read-only. The Monty side is REQ-MINV-0006: the merged map, read-only, and the deadline starts after environment resolution.
- **(8) REQ-INV-0023:** a panicking source yields a typed env-source error, never `Panicked`.

### Record amendments, via req-author

- **sc-cron:**
  - REQ-CRON-0101: the acceptance criterion shows env as names only.
  - REQ-CRON-0109:
    - new title "Each run gets the environment resolved from its source, passthrough and saved map", version 0.2.0;
    - uses the kind's default source when none is named;
    - one MUST merging source < passthrough < saved map (REQ-INV-0018).
  - REQ-CRON-0124: logs at the levels REQ-CRON-0110 allows.
- **sc-invoke:** REQ-INV-0005's rationale covers PATH in the job map.
- **Template:**
  - REQ-RUN-0366: `ai` is the tenth option.
  - REQ-RUN-0005, NFR-CMD-0002: an sc-ai row and allowed dependents (sc-invoke, sc-storage, sc-command).
  - NFR-RUN-0003: rows for `@nuxt/ui` >=4.7.0 with Tailwind and vue-router, and for `dotenvy`.
- **Metadata and purpose lines:**
  - REQ-CMD-0001 and REQ-CFG-0001 ID ranges and purpose;
  - the NFR-RT-0001 ID range;
  - the REQ-DBSX-0001 status list;
  - REQ-UI-0001: the `./ai` entry adds an optional Nuxt UI peer.
- **Proposed ADR amendments, for Rand to ratify:**
  - ADR-RUN-0001 point 4 and ADR-CMD-0002: the bounded Doctor exception (check trait, finding type, one registry of checks, one `doctor` op through `Ops::add`). Named registries of checks, env sources and backends are not operation registries.
  - ADR-RUN-0003: sc-ai → sc-invoke, sc-storage, sc-command; sc-invoke's allowed dependents gain sc-ai.
  - ADR-CFG-0003 items 3–5: DirectoryCache is a value the caller holds, there is no process-global state, and threads and tasks are not built and not forbidden.
  - ADR-RT-0003: database health comes through the adapters' probes and the template's checks.

### Superseded documents

- `docs/architecture.md` B17 section and `docs/sc-cron/monty-generated-example.md`: each gets a header saying it is superseded by ADR-RUN-0025 and phase-n D3/D9. Nothing is deleted.

### Plan changes

- invoke-session cites REQ-INV-0015.
- template-ai:
  - adds the `wizard/answers.schema.json` path;
  - adds the `ai` schema key;
  - lists REQ-RUN-0366 and REQ-RUN-0005;
  - wraps the database probes as checks.
- doctor-db-*: the probe method only.
- doctor-runtime: internal registration.
- cfg-api: FileStamp is private.
- ai-core: lists REQ-RUN-0005.

## D15 — Records pass 3 follow-ups (no new contradictions; 29 of 29 D14 items reflected)

- **(1) Probe dependencies:** the database probe sprints drop their dependency on the doctor sprint, because the probes do not use the Doctor trait (D14.1).
- **(2) "finding" in REQ-DBSQ-0102 and REQ-DBSX-0008:** means an adapter-local result value, not sc-command's finding type. The adapters gain no sc-command edge (D14.1). The template maps it to a Doctor finding. This is recorded on both sprint beads; no record change.
- **(3) ADR-RUN-0003 proposed amendment:** it mirrors REQ-RUN-0005 in full. sc-ai also joins the allowed dependents of sc-storage and sc-command. Rand ratifies the full mirror, and the plan PR says so.
- **(4) REQ-INV-0020 title** is narrower than its statement. Declined: cosmetic, and it binds nothing.
