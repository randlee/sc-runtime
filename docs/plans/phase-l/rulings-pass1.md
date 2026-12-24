# Records pass 1: architect rulings (pyr, 2026-12-23)

Apply with BRIEF.md. RAPTOR=/Users/randlee/github/raptor-worktrees/integration-judge-jev.
Repo at plan/phase-l HEAD (/Users/randlee/github/sc-runtime-worktrees/plan-phase-l). Work in your own
scratch copy; write each amended record to records/<ID>.md (overwrite only after it passes); never edit the repo.
Amendments are minimal: change only what the ruling needs; bump Version minor, Last Updated 2026-12-23,
add "Amended 2026-12-23 in phase-l" provenance.

R1 Transactions. No storage transaction spans a script call (REQ-STO-0104 reruns closures; ADR-RUN-0012
single writer). A script makes one atomic host call `transaction(steps)`: a list of typed CRUD steps and
named-query steps that the host runs in one rerunnable storage transaction. Reads, logging and config calls
run outside it. "Same transaction" in REQ-SCR-0002 means the steps of one transaction call.
R2 Named custom queries. The consumer writes each named query in its engine's SQL inside the generated store
crate (where SQL already lives); the generated service reaches it. sc-script only routes by name. No portable
query layer (NFR-RUN-0204). Works for SQLite, Postgres, MySQL. Shared test case tables exclude named queries;
tests stub their results.
R3 Read-only calls use only sc-storage Reader operations and named read queries; write steps fail typed.
R4 Async host calls, no block_on (NFR-RUN-0002, ADR-RUN-0011). monty-invoke already drives Monty's
start/resume loop (engine.rs:58-111); it gains async host functions: at a FunctionCall the invoker leaves the
blocking worker, awaits the async host fn, then resumes. ScriptHost is async. Python bridge is async I/O.
R5 Script ops in a generated project are ordinary operations: Req/Resp in api-types with a name constant,
descriptions and clap Args (cli feature); one service function runs the script through the service's ScriptHost
impl (service stays the single SQL path; daemon and cli never touch a store); the daemon registers with a
Surfaces value; api/openapi.json and api/mcp-tools.json regenerate.
R6 Access mode is passed to Ops::add-adjacent registration and published as op metadata: MCP tool annotation
readOnlyHint, an OpenAPI operation extension x-access-mode, and CLI help; no metadata registry
(ADR-CMD-0002). sc-script is an allowed dependent of sc-command.
R7 Timeout: a script call timeout cannot exceed sc_transport::HANDLER_TIMEOUT (registration rejects it); when
the handler future is dropped, the call is cancelled (Monty stops at next step/host call; Python worker killed
and replaced).
R8 db = none: script examples keep the config read and logging parts; CRUD and named-query parts are generated
only when db != none.
R9 Bridge protocol is JSON-RPC 2.0 messages framed as JSON lines over stdin/stdout (standard tool, ADR-RUN-0008).
R10 sc-script has one error enum ScriptError (NFR-RUN-0009/ADR-RUN-0006).
R11 Generated pytest suite is a consumer sc-lint test entry `scripts` in template/sc-lint.toml; root `just test`
also runs the crates/sc-script/python pytest suite.
R12 Template wiring: the script registration lives in whole files included/excluded by script_endpoints via the
conditional ignore list; REQ-RUN-0304 gains one permitted Liquid location: the `pub mod scripts;` line of
`crates/daemon/src/lib.rs` and its registration call (corrected in pass 2 to match the record).
R13 Generated layout gains scripts/ (when script_endpoints) and crates/pyext (when python_wheel); daemon and
service gain the sc-script edge; pyext Cargo.toml takes the licence answer.

## Later passes (pass 2-4)

P2-1 REQ-RT-0026: python worker pools need shutdown on daemon cleanup -> ruling R14: sc-script ScriptHost/pool async shutdown(), kills+reaps, deterministic test; template wires into run_with_cleanup; new REQ-SCR-0014
P2-2 tests/unit/** unowned: template+wheel own tests/unit/**; template item updates key-set tests (10 keys); wheel item tests python_wheel rule; amend REQ-RUN-0365 with python_wheel conditional (req-author).
P2-3 REQ-RUN-0369 add sc-script + its unpublished deps (monty-invoke, sc-storage - verify) ; REQ-RUN-0370 add uv (script_endpoints) and maturin (python_wheel).
P2-4 HANDLER_TIMEOUT edge: R15 caller injects max timeout (daemon passes sc_transport::HANDLER_TIMEOUT); no sc-script->sc-transport edge. Amend REQ-SCR-0012.
P2-5 REQ-RUN-0308 amend: named custom queries via SqlReader/SqlWriter raw-SQL seam allowed; add to template record_ids.
P2-6 sqlx Tx raw SQL: R16 new wave-1 track sqlx-raw owning crates/sc-runtime-db-sqlx/** + boundaries/sc-runtime-db-sqlx/**; new REQ (sqlx adapter) raw SQL on Tx, rerun-safe, mirrors REQ-DBSQ-0101. core needs it.
P2-7 REQ-SCR-0012 -> core+python-bridge record_ids; REQ-SCR-0013 -> core+command.
P2-8 REQ-SCR-0003: core+template items add secrets opt-in and writable sc-config layer writes.
P2-9 ADR-RUN-0004 pt3 add sc-script (CanonicalLog port only).
P2-10 REQ-CMD-0012 add readOnlyHint=false for read-write + test.
P2-11 REQ-MINV-0003 amend: async host fns awaited off blocking worker; fix rationale.
P2-12 R17 config set: REQ-SCR-0003 -> host API passes accepted writes to consumer ScriptHost; template ScriptHost writes config/local.json via sc_config::write_file on spawn_blocking and keeps in-memory overlay so later get sees it.
P2-13 plan: CI only installs uv/maturin; builds run in just new / just test (REQ-RUN-0390).
P2-14 core item: release/sc-publish-consumer-input.json entry for sc-script (install.py), publish order after monty-invoke, sc-storage.
P2-15 REQ-RUN-0002 amend: sc-script published crate (README compiled example, 6 package fields, MIT); core item.
P2-16 REQ-RUN-0003 amend: sc-script crates.io version req, patch in checkout validation, registry in release mode; template record_ids.
P2-17 R18 plain-defaults (REQ-RUN-0306): wave-3 end publishes a prerelease of changed crates (monty-invoke, sc-command, sc-runtime-db-sqlx, sc-storage if changed, sc-script) via publisher; template pins it. No record exception.
P2-18 REQ-RUN-0004 rationale "Item 7"->"Item 6".
P2-19 REQ-RUN-0005 success criterion 1 match statement.
P2-20 NFR-RUN-0009 add sc-script/ScriptError.
P2-21 R12 text fixed to lib.rs `pub mod scripts;`; wheel uses two whole-file pyproject variants via ignore list.
P2-22 generated template/.github/workflows/ci.yml installs uv when script_endpoints, maturin when python_wheel (ci.yml already has Liquid conditionals).
P2-23 named read queries: SQLite via SharedDb::read_snapshot_async (REQ-DBSQ-0030); sqlx raw SQL reads on pool outside Tx (extend R16 record).
P3-1 record_ids: 0394/0395/0396 core, 0392 wheel. R19: revert 0704/0705 amendments (v0.1.0 historical)
P3-2 REQ-RUN-0302 amend (script ops are ordinary ops); P3-3 REQ-SCR-0002 on template with per-engine + two-store fixtures; P3-4 REQ-RUN-0354 service +sc-config +sc-observability-types when script_endpoints; P3-5 REQ-DBSX-0004 record_ids
P4-1 key-set test: wave 4 nine keys, wave 5 ten keys
P4-2 scripts/uv.lock made by `uv lock` in just new (template, wheel variant).
R20 transaction(steps): typed CRUD + named WRITE steps only; named reads outside. P2-23's "pool outside Tx" text superseded: sqlx named reads use REQ-DBSX-0004 raw read on a transaction handle (plan already says so).
R21 ScriptEndpoint is a descriptor; daemon plain Ops::add handler calls service:: fn; service fn runs sc-script runner (REQ-RUN-0201).
P4-3 REQ-SCR-0014 on core.
