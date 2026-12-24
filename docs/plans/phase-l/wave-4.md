# Phase l, wave 4 design: template script_endpoints

No prototype (owner, 2026-12-23: finish the plan). Designed from plan.toml track
`template`, waves 1-3 designs and records; line budgets estimated, not measured.

Records: plan.toml track `template` record_ids.

## Answers

- `script_endpoints` (bool, default true) in cargo-generate.toml, wizard/answers.schema.json
  and wizard pages; additive, no schema version bump; key-set tests: nine keys.
- Fixtures: default (script_endpoints=true, sqlite), script_endpoints=false, postgres,
  mysql, two-store sqlite-postgres.

## Generated project (when script_endpoints)

```rust
// crates/api-types
pub const SCRIPT_MONTY_OP: &str = "script.monty_example";
pub const SCRIPT_PYTHON_OP: &str = "script.python_example";
#[derive(Serialize, Deserialize, JsonSchema, clap::Args)] pub struct ScriptExampleReq { pub name: String }
#[derive(Serialize, Deserialize, JsonSchema)] pub struct ScriptExampleResp { pub greeting: String, pub count: u64 }

// crates/service
pub struct ServiceScriptHost { /* stores by name, sc_config path, overlay: Mutex<Map>, log: Arc<dyn CanonicalLog> */ }
#[async_trait] impl sc_script::ScriptHost for ServiceScriptHost { /* config_set: sc_config::write_file on spawn_blocking + overlay (R17) */ }
pub async fn script_monty_example(rt: &ScriptHandle<ScriptExampleReq, ScriptExampleResp>, req: ScriptExampleReq, info: CallInfo) -> Result<ScriptExampleResp, ServiceError>;
pub async fn script_python_example(/* same */) -> Result<ScriptExampleResp, ServiceError>;

// crates/daemon/src/scripts.rs (`pub mod scripts;` in lib.rs, R12)
pub fn build_runtime(host: Arc<ServiceScriptHost>, scripts_dir: &Path) -> Result<ScriptRuntime, ScriptError>;
pub fn register(ops: &mut Ops, rt: &ScriptRuntime, max_timeout: Duration) -> Result<(), ScriptError>; // Ops::add_with_access
```

- Named queries per engine in the generated store crate: SQLite reads via
  `SharedDb::read_snapshot_async` (store-sqlite enables sc-runtime-db-sqlite `sync`+`async`);
  sqlx reads via REQ-DBSX-0004 `SqlReader::query`; named writes via `SqlWriter`.
- scripts/: `pyproject.toml`, `uv.lock` from `uv lock` in `just new`, `monty_example.py`,
  `python_example.py` (`def handle(input, host)`): config + log always; CRUD + named query
  when db != none.
- Daemon `run_with_cleanup` awaits `ScriptRuntime::shutdown`.
- Tests: in-process Rust contract test on DaemonFixture, Monty test, pytest via
  `sc_runtime` fixtures (run by generated `just test`), named-query test per engine,
  two-store CRUD test, shutdown leaves no worker.
- CI: crates resolved from the checkout (REQ-RUN-0369); rendered ci.yml installs uv;
  wave-3 prerelease versions pinned for the crates.io defaults job (R18).
