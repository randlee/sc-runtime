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
