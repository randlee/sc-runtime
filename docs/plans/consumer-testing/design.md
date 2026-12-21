# Consumer testing: design

Status: draft for owner review. Measured 2026-12-20.
Develop = `design/consumer-testing` (worktree off develop). Wave = `wave/phase-j-4` at `0479f1a`.
All paths below are relative to the wave checkout unless marked "develop".

## 1. Problem and goal

Owner's goal (Rand): "look at all of the consumer variants and come up with an architecture to support testing the variants and minimizing consumer code/testing burden."

Today every generated app gets about 4,800 lines of test code, roughly 84% of which is the same in every app apart from names. When the template changes, each app must re-merge those lines by hand. Two UI tests start the real daemon binary. Some projects prohibit that, and others have singleton rules that make it unsafe.

Goal:
- Move the generic test logic into code that sc-runtime publishes and versions.
- Have generated apps carry only invocations of that code, plus the app's own tests.
- Keep the app's daemon out of the default test run.

The owner asked for two pieces:
- a published crate (here, a feature) that consumers use for testing only;
- a generated `<app>-testing` crate that the client extends. Client `.rs` code lives in separate files from generated code.

## 2. Consumer-variant matrix

Template answers (`template/cargo-generate.toml`):

| Answer | Values | Source |
|---|---|---|
| `db` | none, sqlite, postgres, mysql, sqlite-postgres, sqlite-mysql | :31-35 |
| `mcp` | bool, default true | :37 |
| `cron` | bool, default false | :42 |
| `ui` | none, web, web-desktop | :177-181 |
| `mcp_app` | bool, default false | :183 |

That is 6 × 2 × 2 × 3 × 2 = 144 combinations. Every combination shares one daemon shape, so suites depend on single answers, not on combinations. Section 4 shows the mapping.

Direct crate consumers, which use the crates rather than the template:

| Consumer | Uses | Found locally |
|---|---|---|
| beads-cache | sc-command | not in `~/github`; unverified |
| sc-config-py | sc-config (`crates/sc-config-py/Cargo.toml:23`) | in-tree; it does not use sc-command or sc-transport |
| sc-runtime-bd-example | sc-runtime | not in `~/github`; unverified |

## 3. Current state (measured)

### 3.1 Template test lines (wave)

Measured with `wc -l`. It counts `tests/` directories, `*_tests.rs`, `ui/test/` and the parity and tbls files. Inline `#[cfg(test)]` modules in `src/` are not counted (20 files). Generated tbls JSON and YAML data (389 lines) is excluded.

| Category | Files | Lines |
|---|---|---|
| **App-specific** | cli/tests/widget.rs 278, widget_mcp.rs 371, daemon/tests/application_storage.rs 106, ui/test/WidgetForm.test.ts 24 | **779** |
| Store conformance and pairing | schema/tests/pairing.rs 508, store-adaptor/tests/adaptor.rs 613, store-sqlite/tests/membership.rs 140, schema/tests/support/{store_helpers 93, engine_store_contract 133, tbls 229}, common/{membership_toml 47, mod 5}, store-adaptor/src/layout_tests.rs 30, daemon/tests/support/sqlite.rs 14 | 1,812 |
| Surface parity | daemon/tests/parity.rs 144, bridge_parity.rs 77, ui/test/parity.mjs 40, ui/parity.json 5 | 266 |
| Transport and response shape | cli/tests/transport_json.rs 226, daemon/tests/response_schema.rs 182, api_snapshots.rs 95, support/snapshots.rs 23 | 526 |
| Config, logging, observability | daemon/tests/{logging_config 23, default_config 52, observability 116, support/project 59}, cli/tests/{config_failure 33, support/report_only 74}, daemon/src/observability_adapter_tests.rs 547 | 904 |
| View, desktop, UI smoke | daemon/tests/view.rs 113, ui/test/{view.spec 63, smoke.spec 17, desktop.spec 93, view-host.html 28, daemon.ts 63}, desktop/tests/native-smoke.sh 102 | 479 |
| CLI open shims | cli/tests/open/{none 3, sqlite 8} | 11 |
| **Generic total** | | **3,998** |
| **All** | | **4,777** |

The brief's figures were about 4,100 total and 3,300 generic. Those match this table if you drop `observability_adapter_tests.rs` (547, in `src/`) and `native-smoke.sh` (102): 3,998 − 649 = 3,349. On develop the same scan finds 3,038 lines, because develop has no UI, parity, view or desktop tests yet.

### 3.2 How tests start the daemon today

- Most Rust tests already run the daemon in-process through `sc_runtime::testing::DaemonFixture`. Examples: widget.rs, widget_mcp.rs, response_schema.rs:48, parity.rs, bridge_parity.rs, observability.rs, view.rs and default_config.rs.
  - DaemonFixture calls `Daemon::builder().run()` on a dedicated thread. It binds a real endpoint and holds `daemon.lock` in a temporary instance root (`crates/sc-runtime/src/testing.rs:1-11, 110-112`).
  - It is not a test variant and does not weaken the lock.
  - It still costs a socket, a thread and a lock per test.
- `ui/test/daemon.ts:15,20` runs `cargo build` and then spawns the real daemon binary. smoke.spec.ts and view.spec.ts use it. This is the case the owner called risky.
- `daemon/tests/parity.rs:63` spawns `node parity.mjs` against a DaemonFixture.
- `observability_adapter_tests.rs:128-189` re-executes the test binary and sends it `kill -KILL` or `taskkill`.
- `transport_json.rs:47` re-executes the test binary with a cleared environment.
- The UI and Rust test trees contain no `sleep` calls.

### 3.3 Existing test support

| Item | Where | Gate |
|---|---|---|
| `DaemonFixture` | crates/sc-runtime/src/testing.rs (482 lines) | `test-util` = `["dep:tempfile", "sc-transport/test-hooks"]` (crates/sc-runtime/Cargo.toml:19), lib.rs:67-68 |
| transport hooks | crates/sc-transport/src/client.rs:77,159 | `test-hooks = []` (Cargo.toml:19) |
| observability capture | crates/sc-command/src/observability.rs:120-123 | `test-util = []` (Cargo.toml:21) |
| sqlite test util | crates/sc-runtime-db-sqlite | `test-util = []` (Cargo.toml:21) |
| hexide-testing 0.1.0 | **crates/hexide-testing, still an in-tree workspace member** (Cargo.toml:18, also on develop at Cargo.toml:17) | path dependency of sc-runtime, sc-transport, sc-config, db-sqlite, desktop |
| Envelope and error codes | crates/sc-command/src/envelope.rs, error.rs | public |
| Production router | crates/sc-runtime/src/router.rs (private module); the app supplies `FnOnce(S) -> OpenApiRouter` (builder.rs:182) | — |
| OpenAPI snapshot | per app: `api/openapi.json`, checked by daemon/tests/api_snapshots.rs:12-17 | — |

## 4. Architecture

### 4.1 Single contract source

There is one contract, with three parts:
- the app's committed `api/openapi.json`;
- `sc_command::Envelope`;
- the sc-command error codes.

Every layer checks against these and nothing else. A stub, harness or UI fake that disagrees with them fails.

The Envelope and error codes belong to sc-command, not sc-runtime. L1 therefore re-exports them; it does not redefine them.

### 4.2 Layers

```
L4  real daemon       opt-in: env-gated CI job or VM       (NFR-RUN-0010 escape)
L3  <app>-testing     generated macro invocations + src/app/ (client-owned)
L2  sc-runtime-ui/testing   stubClient, fakeClient, runParity (TS)
L1  sc-runtime test-util    RouterHarness, DaemonStub, assert_code!, suite macros
    store crates test-util  store_conformance! bodies
L0  hexide-testing          hang guard, virtual time, guarded waits, child env
```

#### L0: hexide-testing

- No change; it stays the base for deterministic tests.
- Open point: the brief says it is published from the hexide repository, but this tree still builds it from the path `crates/hexide-testing`. The Cargo.toml comment says it "moves to the hexide repository after its first publish". Before L1 depends on it, switch the dependency to `hexide-testing = "0.1"` from crates.io and remove the workspace member.

#### L1: sc-runtime `test-util` (extend the existing feature)

Recommendation: extend the existing `test-util` feature instead of adding a `testing` feature or a separate crate.
- The feature already exists and already gates `pub mod testing`.
- A second feature name would add drift.
- A separate crate would need the router made public, which ADR-RUN-0024 counts as public growth anyway, and that crate would drift from the router.

NFR-RUN-0010 accepts "the `testing` module ... and a feature that only gates that module" (docs/staging/NFR-RUN-0010/requirements.md, acceptance criterion 1).

```rust
// sc_runtime::testing  (feature "test-util")

/// Production router built by the same private fn DaemonBuilder::run uses,
/// served through tower::ServiceExt::oneshot. No socket, process, thread or lock.
pub struct RouterHarness { /* axum::Router */ }
impl RouterHarness {
    pub fn from_builder<S>(b: DaemonBuilder<Ready<S>>) -> Result<Self, RuntimeError>;
    pub async fn call(&self, op: &str, input: serde_json::Value) -> Reply;     // HTTP op
    pub async fn mcp(&self, tool: &str, input: serde_json::Value) -> Reply;    // MCP mount
    pub fn openapi(&self) -> &utoipa::openapi::OpenApi;
}

/// Parsed reply: status plus sc_command::Envelope, already validated against the OpenAPI schema.
pub struct Reply { pub status: u16, pub envelope: sc_command::Envelope }

/// Scripted tokio server on a temporary sc-transport endpoint. Shares no daemon code.
/// Each scripted reply is validated against the OpenAPI snapshot and the Envelope type
/// when the stub is built, so a stub cannot drift from the contract.
pub struct DaemonStub { /* JoinHandle, Endpoint */ }
impl DaemonStub {
    pub async fn start(openapi: &Path, script: Script) -> Result<Self, StubError>;
    pub fn endpoint(&self) -> &sc_transport::Endpoint;
    pub fn client(&self) -> &sc_transport::Client;
    pub fn calls(&self) -> Vec<RecordedCall>;   // order-preserving, for assertions
    pub async fn shutdown(self);
}
pub struct Script(Vec<Step>);               // serde; same JSON as L2 stubClient
pub struct Step { pub op: String, pub input: Option<Value>, pub reply: Value, pub status: u16 }

#[macro_export] macro_rules! assert_code { ($reply:expr, $code:literal) => { /* matches envelope.error.code */ } }

/// Declarative macros. Each expands to #[tokio::test] fns built on RouterHarness.
#[macro_export] macro_rules! contract_suite  { (builder = $b:expr, ops = [$($op:literal),*]) => { .. } }
#[macro_export] macro_rules! surface_parity  { (builder = $b:expr, ops = [$($op:literal),*], mcp = $on:literal) => { .. } }
```

- `DaemonStub` is deterministic. It replies in script order, and an unscripted call returns a typed `STUB.UNSCRIPTED` error. It has no timers and waits only through the hexide-testing guarded wait.
- `contract_suite!` checks, for every listed op:
  - the response matches the OpenAPI schema;
  - error replies carry a known error code;
  - the committed snapshot matches the code.
  It replaces response_schema.rs, api_snapshots.rs and snapshots.rs.
- `surface_parity!` checks that HTTP, MCP and the CLI envelope agree per op. It replaces parity.rs, bridge_parity.rs and parity.mjs/parity.json.
- Proc macros are not needed. Op lists are literals, and the builder expression is an ordinary value.
- `DaemonFixture` stays for the few tests that need a real endpoint: transport_json and observability. It is not removed.

Records affected:
- ADR-RUN-0024: new public items and a new `docs/api/sc-runtime.txt` snapshot.
- NFR-RUN-0010: acceptance criterion 1 needs a wording check for the new items.
- REQ-RT-0009: shutdown_on is used by the fixture only.

#### Store crates: `test-util`

```rust
// sc_runtime_db_sqlite::testing / sc_runtime_db_sqlx::testing (feature "test-util")
pub trait ConformanceStore { async fn open_fresh() -> Result<Self, StoreError> where Self: Sized; }
#[macro_export] macro_rules! store_conformance { (engine = $ty:ty) => { /* pairing, membership, adaptor round-trips */ } }
pub fn remote_url(engine: Engine) -> Option<String>; // reads SC_TEST_POSTGRES_URL / SC_TEST_MYSQL_URL
```

- SQLite runs in memory and always runs.
- Postgres and MySQL cases call `remote_url`. When the variable is unset, the test reports "skipped: SC_TEST_POSTGRES_URL unset" and returns, without failing and without retrying.
- The suite replaces the generic bodies of pairing.rs, adaptor.rs, membership.rs, store_helpers.rs and engine_store_contract.rs.
- The tbls schema snapshot (tbls.rs) stays per app, because the schema is app data. The comparison helper moves into the macro.

Records affected: ADR-RUN-0026 (the SQLite public surface) and the `docs/api/sc-runtime-db-*.txt` snapshots.

#### L2: `sc-runtime-ui/testing` (npm subpath export)

```ts
export function stubClient(script: Step[]): Client;        // same JSON Step shape as DaemonStub
export function fakeClient(handlers: Record<string, (input: unknown) => Envelope>): Client;
export async function runParity(cases: ParityCase[], clients: { http: Client; mcp?: Client }): Promise<ParityReport>;
```

- It replaces `ui/test/daemon.ts`, so no daemon is spawned in default UI tests.
- It also replaces the body of `parity.mjs`.
- Component and view tests use `stubClient` or `fakeClient`.
- Playwright smoke and view specs run against a static build with `stubClient` injected.

This adds a package export (`packages/sc-runtime-ui/package.json` exports, currently `.` only). There is no Rust ADR-RUN-0024 impact, but the npm surface needs the same approval in principle.

#### L3: generated `<app>-testing` crate

This is a workspace member and a dev-only crate. It is never a dependency of the daemon.

```
crates/<app>-testing/
  Cargo.toml                 generated; dev-deps on sc-runtime[test-util], store crate[test-util]
  src/lib.rs                 generated: `mod generated; pub mod app;` — never edited
  src/generated/mod.rs       generated: macro invocations only
  src/generated/contract.rs  contract_suite!(builder = <app>_daemon::builder_for_test(), ops = [...])
  src/generated/parity.rs    surface_parity!(..)             (mcp && ui != none)
  src/generated/store.rs     store_conformance!(engine = ..) (db != none)
  src/app/mod.rs             client-owned; created once if absent, never overwritten
  tests/app_*.rs             client-owned spec files
  ui/test/*.test.ts          client-owned UI specs (L2)
```

Regeneration rule:
- Regeneration writes only `Cargo.toml`, `src/lib.rs` and `src/generated/**`.
- It never writes `src/app/**`, `tests/app_*.rs` or client UI specs.
- A template test enforces the rule. It generates a project, writes a sentinel file into each client path, regenerates, and asserts that every sentinel byte survives and that each generated file contains only `use` lines and macro invocations (checked by a syn parse).

`builder_for_test()` is the app's ordinary `builder()`. Its stores point at a temporary root. It has no test branch.

Answer-to-suite table:

| Answer | Suite turned on | Starts daemon? |
|---|---|---|
| always | `contract_suite!`, config/logging assertions | no (RouterHarness) |
| `db != none` | `store_conformance!(engine)` for each engine in the answer | no |
| `db ∈ {postgres, mysql, sqlite-*}` | remote cases, env-gated | no (external DB only) |
| `mcp` | `surface_parity!(mcp = true)` | no |
| `cron` | cron op cases inside `contract_suite!` | no |
| `ui = web` | L2 `stubClient` specs, parity via `runParity` | no |
| `ui = web-desktop` | as web, plus desktop bridge parity in-process | no |
| `mcp_app` | view resource contract cases | no |
| opt-in | L4 real-daemon smoke | yes, env-gated or VM |

#### L4: real-daemon tests

- These are opt-in only. They run when `SC_REAL_DAEMON=1` is set in a CI job on a disposable runner, or on a VM.
- They are the only place `native-smoke.sh` and a spawned binary may run.
- They are not part of `cargo test` or `npm test` by default.

#### Direct consumers

| Consumer | Uses |
|---|---|
| beads-cache | sc-command `test-util`, hexide-testing; `DaemonStub` when it talks to a daemon (pulls sc-transport `test-hooks` via sc-runtime `test-util`) |
| sc-config-py | hexide-testing only; no daemon surface |
| sc-runtime-bd-example | the same suite macros as L3, called by hand |

## 5. Test-burden model

Denominator: test lines in a freshly generated wave-template app with all answers on (4,777, §3.1). Countermetric: the count of assertions listed below that still run. It must not fall.

| Category | Today | Target in app | Moves to |
|---|---|---|---|
| App-specific | 779 | ~779 (unchanged; the client's own) | — |
| Store conformance | 1,812 | ~60 (invocation + tbls snapshot data) | store crates `test-util` |
| Surface parity | 266 | ~15 | L1 `surface_parity!`, L2 `runParity` |
| Transport and shape | 526 | ~40 (transport_json kept slim) | L1 `contract_suite!` |
| Config/logging/obs | 904 | ~120 | sc-runtime / sc-command tests (adapter kill test moves to sc-runtime) |
| View/desktop/UI smoke | 479 | ~60 | L2 stubs; native-smoke to L4 |
| Open shims | 11 | 0 | generated |
| **Generic** | **3,998** | **~295** | |

These targets are estimates. The spike (§8) measures the real figures for two categories.

Assertions that must remain, whether in the app or in the published suite:
1. Every op's response validates against `api/openapi.json`, and the committed snapshot equals the generated one.
2. Every error reply carries a known code; `assert_code!` is used, not a status-only check.
3. HTTP, MCP and CLI return identical envelopes for each parity op.
4. Pairing and membership round-trip on every engine selected; the tbls snapshot matches the schema.
5. The undeclared environment variable canary (transport_json.rs:48) still fails.
6. Config failure exits with a typed error.
7. Logging and observability are emitted and captured for one request.
8. A UI form submits, and an error code renders.
9. `daemon.lock` contention is still tested once, in sc-runtime itself, not in each app.

Pathologies to watch for:
- Moving assertions into a macro and then letting the macro skip them is gate self-weakening.
- Counting skipped remote-DB cases as passes is proof-class inflation.

## 6. How each constraint is met

| Constraint | How |
|---|---|
| NFR-RUN-0010: no test daemon | RouterHarness builds the production router through the same private fn as `run`. DaemonStub shares no daemon code and is a contract stub, not a daemon variant. No `cfg` is added in daemon code paths. |
| NFR-RUN-0010: no test switch | `builder_for_test()` is the app's normal builder with a temporary root. The only feature is `test-util`, which gates the `testing` module (allowed by acceptance criterion 1). |
| NFR-RUN-0010: singleton untouched | RouterHarness takes no lock. DaemonFixture keeps taking the real lock in a temp root. Real-daemon tests go to L4 on a VM. |
| ADR-RUN-0024 | Each new public item is listed in §9 for approval. CI's `cargo public-api` diff (ADR line 3029) enforces it. |
| Flaky-test ban | No sleeps. DaemonStub replies in script order and fails unscripted calls with a typed error. Waits use hexide-testing guarded waits. Remote DBs are env-gated skips, not retried. |
| Projects that forbid running their daemon | The default suites start nothing. |

## 7. Migration path

1. Make hexide-testing a crates.io dependency and remove the in-tree member.
2. Add RouterHarness, `assert_code!` and `contract_suite!` to sc-runtime `test-util`, and dogfood them in sc-runtime's own tests (`crates/sc-runtime/src/tests/openapi.rs`).
3. Add `store_conformance!` to db-sqlite, then to db-sqlx.
4. Add DaemonStub and `surface_parity!`.
5. Publish the `sc-runtime-ui/testing` export, then retire `daemon.ts` and `parity.mjs`.
6. Template:
   - add `crates/<app>-testing` with generated invocations;
   - delete the replaced files;
   - add the regeneration-rule test.
7. Move native-smoke and any spawned-binary checks to an L4 job.
8. Existing apps:
   - add `<app>-testing`;
   - move the app's own tests into `src/app/`;
   - delete the generic files.
   A migration note lists which old file maps to which suite.

## 8. Spike plan

Scope: one generated app with `db=sqlite`, `mcp=true` and `ui=web` (other answers off), moved onto `contract_suite!` and `store_conformance!` only. Parity, L2 and DaemonStub are out of scope.

Steps:
1. Generate the app from the wave template at a recorded commit. Record the `wc -l` of every test file (the baseline).
2. Run `cargo llvm-cov` on the app workspace. Record the line and region coverage of `service`, `store-adaptor`, `store-sqlite` and `daemon`.
3. Implement minimal `RouterHarness`, `assert_code!` and `contract_suite!` in a spike branch of sc-runtime, and `store_conformance!` in db-sqlite.
4. Replace response_schema.rs, api_snapshots.rs, snapshots.rs, pairing.rs, adaptor.rs, membership.rs, store_helpers.rs and engine_store_contract.rs with invocations.
5. Re-run the tests and coverage. Check each assertion in the §5 list for 1, 2 and 4.

Measure:
- lines removed from the app;
- lines added to sc-runtime and db-sqlite;
- the coverage delta for each crate;
- §5 assertions lost (it must be 0);
- whether any test needs a socket or lock (it must be none).

Pass:
- assertions lost = 0;
- the coverage drop is within 1 point per crate, or is explained by naming the lines no longer covered;
- `cargo test` passes three runs in a row under `--test-threads=1` and the default thread count, with no sleeps.

### Results

Spike: branch `spike/consumer-testing` at 1fcd499. Full results are in `docs/plans/consumer-testing/spike-results.md` on that branch.

- **Generated app:** db=sqlite, mcp=true and cron=false, generated from develop. Develop's template has no `ui` answer, so ui=web couldn't be tested.
- **Tests:** 78 passed before and 82 after, with clippy clean.
- **Mutation checks:** a wrong error code, a wrong error kind and a removed `/ready` route each make the new suite fail.
- **Lines removed:** 2,802 to 2,598 app test lines, 204 lines (7%). Two thirds of that came from the engine store contract, which is the weakest fit.
- **Library cost:** about 1,020 lines in sc-runtime.
- **New checks the old tests lacked:** the strict four-key envelope, the HTTP status derived from the error kind, `x-request-id`, and 4xx/404 on malformed or unknown requests.
- **Coverage lost:**
  - two transport tests became Unix-only, because `DaemonStub` has UDS only;
  - `timed_out_vector` wasn't moved, because the stub has no never-answer mode;
  - postgres/mysql aren't converted;
  - one test per suite rather than one per operation.
- **Gaps the spike found:**
  - sc-runtime has no runtime operation registry, so the app lists its operations again and a new route with no case goes unnoticed;
  - `store_conformance!` names the template's schema-crate API, so it can't be tested inside sc-runtime.
- **Changes to production code:** none made public. One `cfg(feature = "testing")` `pub(crate)` method, `DaemonBuilder::assemble_in_process`, shares assembly with `run` and takes no lock. It needs an NFR-RUN-0010 ruling. The alternative is an ungated `pub(crate) assemble`.

What the spike means for the design:
- The REST contract suite and `DaemonStub` work. They are worth having for the new checks and for consistency across apps, not for line savings.
- The large reductions estimated in section 5 depend on the parity, UI and desktop suites, which exist only on wave/phase-j-4. A second measurement there is needed before committing to the 295-line target.
- Before records are written:
  - add an operation registry, so suites derive the operation list;
  - add TCP and never-answer modes to `DaemonStub`;
  - move `store_conformance!` to the template's schema crate.

### Spike 2 results (branch `spike/consumer-testing-2`, 0986592)

Full report: `docs/plans/consumer-testing/spike2-results.md` on that branch.

- **Apps measured** on the wave-4 template: bare, mcp and full (sqlite, mcp, cron, web-desktop, mcp_app). Tests went 117→122, 69→73 and 67→71, all passing. Seven mutation checks were all caught, including a new route with no case.
- **Saving:** a constant 216 lines per app (5–13%), because the generic test files are identical across variants. Nothing moved for the ui, web-desktop or mcp_app answers: their parity, view and desktop tests compare real surfaces and bundles.
- **Library cost:** about 1,020 lines. It breaks even at about 6 consumers. The known direct consumers add bd-example (~170) and sc-runtime-desktop (~60), both estimates. btit wasn't on disk.
- **Coverage lost:** the describe()==router-doc check, and the real-socket and Host-check path for failure bodies. The suite adds about 25 assertions the apps didn't have.
- **Operation list:** taken from the app's own `/openapi.json`, so no registry was added (ADR-RUN-0001 point 4).

**What spike 2 means for the design:** the harness/stub layer is a coverage and consistency win, not the main saving. About 3,400 lines are copied verbatim into every generated app and untouched by it: the observability adapter tests (547), pairing, tbls and the store contract. Those are where the per-consumer saving is. The next design pass should move them into library suites shipped by the crates that own the behaviour: sc-runtime observability, the store crates, and the schema crate.

## 9a. Owner rulings (Rand, 20 Dec 2026)

- **a. Router assembly:** no feature-gated method in `DaemonBuilder`. The existing `assemble` becomes `pub(crate)` without a feature gate, and `testing.rs` calls it. Production code holds nothing test-only (NFR-RUN-0010).
- **b. Public test items** (ADR-RUN-0024), all behind the off-by-default `testing` feature:
  - Approved: `RouterHarness`, `DaemonStub` and its script types, `Case`/`Expect`/`run_cases`, and `contract_suite!`.
  - Rejected: the axum and tempfile re-exports.
  - Moved: `store_conformance!` goes to the template's schema crate.
- **c. Second spike before records:** run on the wave-4 template, with a runtime operation registry and `DaemonStub` TCP and never-answer modes. Records are written only if the measured saving justifies the library code.

## 9. Owner decisions

1. **A feature or a crate for L1?** Recommendation: extend the existing `test-util` feature on sc-runtime and the store crates. Do not add a separate crate or a new `testing` feature name. This keeps the router private and avoids drift.
2. **Public items to approve under ADR-RUN-0024.** Recommend approving:
   - in `sc_runtime::testing`: `RouterHarness`, `Reply`, `DaemonStub`, `Script`, `Step`, `RecordedCall`, `StubError`, and the macros `assert_code!`, `contract_suite!` and `surface_parity!`;
   - in the store crates' `testing`: `ConformanceStore`, `store_conformance!` and `remote_url`;
   - the npm export `sc-runtime-ui/testing`.
   Recommend rejecting any public router accessor outside `testing`.
3. **Which phase?** Recommendation: after phase J lands, because the template UI and parity tests exist only on the wave branch. Steps 1–4 of §7 go in the next phase, and the template switch-over in the phase after it, so consumers get one release with both paths.
4. **The L4 runner:** an env-gated CI job on a disposable runner, or a VM only? Recommendation: an env-gated CI job on a disposable runner, plus a documented VM recipe for local use, as NFR-RUN-0010 names.

## 10. Records to write afterwards

- ADR-RUN-0024 new version: approve the §9.2 items and update `docs/api/sc-runtime.txt` and `docs/api/sc-runtime-db-*.txt`.
- ADR (new): consumer test layering L0–L4, with the single contract source.
- REQ (new): `RouterHarness` runs the production router with no socket, lock or thread.
- REQ (new): `DaemonStub` validates every scripted reply against OpenAPI and the Envelope when it is built.
- REQ (new): suite macros `contract_suite!`, `surface_parity!` and `store_conformance!`, with their assertion lists (§5 items 1–4).
- REQ (new): the generated `<app>-testing` regeneration rule, with its template test.
- REQ (new): `sc-runtime-ui/testing` provides `stubClient`, `fakeClient` and `runParity`, with the shared Step format.
- NFR (new): default consumer test runs start no daemon process; L4 is opt-in.
- NFR-RUN-0010 wording check: name RouterHarness and DaemonStub as not test variants.
- ADR-RUN-0026 amendment: the store `testing` surface.
