# Consumer testing spike results

Branch `spike/consumer-testing` (off `develop`). Throwaway spike; no PR.

Question: how much of a generated app's generic test code can move into
sc-runtime library test support, and what coverage is lost doing it?

## What was built (feature `testing`, implies `test-util`)

| Item | File | Lines |
|---|---|---|
| `RouterHarness`, `HarnessResponse`, `block_on`, `temp_dir` | `crates/sc-runtime/src/testing/harness.rs` | 175 |
| `Case`, `Expect`, `run_cases`, `check_*` (envelope, health, openapi, malformed body, unknown path) | `.../testing/contract.rs` | 215 |
| `contract_suite!`, `store_conformance!` | `.../testing/macros.rs` | 265 |
| `DaemonStub`, `StubScript`, `RecordedRequest` (UDS, unix only) | `.../testing/stub.rs` | 208 |
| library's own tests for the above | `crates/sc-runtime/tests/testing_support.rs` | 95 |
| shared assembly extracted from `run` (`assemble`, `with_production_layers`, `assemble_in_process`) | `crates/sc-runtime/src/builder.rs` | +76 / -15 |

`RouterHarness::start(builder)` runs the same `assemble` function and the same
layers (request timeout, request-id, metrics) that `DaemonBuilder::run` uses,
then drives the router with `tower::ServiceExt::oneshot`. No lock, no socket,
no signal handlers, no `daemon.lock`. `run` and the harness share one
function, so the harness cannot drift from production assembly.

`DaemonStub` is an axum server on `sc_transport::bind(Endpoint::Uds(tmp))`. It
imports nothing from the builder, lock or router modules. Scripted envelopes are
serialized, decoded again as `Envelope<Value>`, and the HTTP status is derived
from the envelope (200 or `ErrorKind::http_status_code`), so a script cannot
disagree with its own body. `raw()` bytes are explicitly unchecked and exist to
drive client decode failures.

hexide-testing: used for `await_guarded` (the 1800 s hang guard) around every
router call. No virtual clock was needed: nothing here reads time. No sleeps
anywhere; the stub records a request before replying, so a returned client call
implies the record exists.

## Generated app

Generated with the template pipeline (`scripts/new_project.py` steps
`cargo generate`, checkout patch, `sc-compose render`; the `just setup/lint/test/
build` recipes were skipped to keep CPU low) with
`project_name=widget-app db=sqlite mcp=true cron=false`.

`ui=web` could not be honored: `wizard/answers.schema.json` has no `ui`
property (additionalProperties false) and there is no `template/ui` directory
or `template/ui/test`. The generated app has no UI tests, so none were measured.

The app lives in `scratch/widget-app` (git-ignored through `.git/info/exclude`,
not committed). The app edits are saved as
`docs/plans/consumer-testing/widget-app-tests.patch`.

## Before and after (app test lines)

Scope: all `tests/**/*.rs` and `*_tests.rs` files plus the two inline
`#[cfg(test)]` modules that were touched (`daemon/src/routes.rs`,
`store-sqlite/src/lib.rs`). Other inline test modules (api-types, cli lib,
schema lib, daemon cron/mcp/main) were not counted before or after.

| Category | Before | After | Delta |
|---|---|---|---|
| REST route registration (`routes.rs` inline tests) -> `rest_contract.rs` | 55 | 53 | -2 |
| Hand-rolled HTTP stub servers (whole files `widget.rs` 235 -> 184 and `transport_json.rs` 226 -> 214; the stub test, `read_http_request` and decode vector inside them were replaced) | 461 | 398 | -63 |
| Engine store contract (`engine_store_contract.rs` + include + test fn) | 133 + 6 + 5 = 144 | 5 | -139 |
| Not touched (cross-adapter, CLI, MCP, observability, pairing, storage, config) | 2 142 | 2 142 | 0 |
| Total in scope | 2 802 | 2 598 | -204 |

Dedicated test files alone: 2 411 -> 2 268 lines (-143). Library cost of the
design: 863 lines in `src/testing/` plus 95 lines of library tests plus a net
+61 in `builder.rs` = about 1 020 lines in sc-runtime to save 204 in one app.
It pays back only across many generated apps, and the saving per app is about
7 percent of its test code. Most of the app's test lines
are app behavior and did not move. (Untouched: 2 142 of 2 802.)

Test counts: 78 passing before, 82 after, 0 failing in both
(`tests-before.txt`, `tests-after.txt`). Diff of the name lists:

```
- routes::tests::openapi_paths_match_api_types
- tests::engine_store_contract
+ rest_contract::envelope_contract
+ rest_contract::health_is_liveness
+ rest_contract::malformed_bodies_are_client_errors
+ rest_contract::openapi_lists_ops_and_omits_absent
+ rest_contract::unknown_path_is_not_found
+ tests::conformance::engine_store_contract
```

Real output, before (`cargo test --workspace -j4`, cold target dir; the
`panicked` line in the after log is the intentional panic inside the existing
`observability_adapter_tests` that the test catches, not a failure):

```
78 passed, 0 failed (sum of every "test result" line; `grep -E '^test .* ok$'` also counts 78)
cargo test --workspace -j4  33.97s user 8.92s system 110% cpu 38.818 total
```

After:

```
rest_contract: test result: ok. 5 passed; 0 failed
tests::conformance::engine_store_contract ... ok
82 passed, 0 failed (sum of every "test result" line)
cargo test --workspace -j4  17.45s user 3.38s system 191% cpu 10.874 total
```

Also run: `cargo test -p widget-app-daemon --no-default-features` (general-db off):
`rest_contract` 5 passed, whole daemon crate ok.
`cargo clippy --workspace --all-targets -- -D warnings` on the app: clean.
`cargo clippy -p sc-runtime --all-targets [--features testing] -- -D warnings`: clean.
`cargo test -p sc-runtime --features testing`: all suites ok (50 + 12 + 4 + 3 + 7
+ doctests), including the existing lifecycle/assembly tests after the `run` refactor.

## Assertions removed and their replacements

| Removed assertion | Where it was | Replacement |
|---|---|---|
| `/ops/widget.create` in OpenAPI paths | `routes::tests::openapi_paths_match_api_types` | `check_openapi` over every `cases` path, via `GET /openapi.json` on the assembled router |
| `/ops/widget.get` in OpenAPI paths | same | same |
| `/ready` in OpenAPI paths | same | `present_paths: [{ path: "/ready" }]` (see mutation note) |
| `/ops/widget.delete`, `/ops/delete.row` in OpenAPI paths (general-db) | same | `cases` entries with `#[cfg(feature = "general-db")]` |
| delete paths absent when general-db is off; create/get/ready present | `openapi_paths_omit_general_delete` | `absent_paths` with `#[cfg(not(feature = "general-db"))]`; passes under `--no-default-features` |
| CLI prints the daemon's envelope unchanged (version "9", extra keys kept) | `widget.rs::cli_keeps_unknown_envelope_content` | same assertion against `DaemonStub` + `StubScript::envelope`; plus `stub.requests().len() == 1` |
| `Client` maps non-JSON body to `TRANSPORT.RESPONSE_DECODE` | `transport_json.rs::response_decode_vector` | same assertion against `StubScript::raw` |
| every assertion of the engine store contract (write/read, replace, case-distinct ids, failed batch atomic, missing table, batch and payload limits) | `schema/tests/support/engine_store_contract.rs` | `store_conformance!`, text lifted verbatim, ran green |

Mutation checks (real runs, quoted failures):

- changing the expected code to `WIDGET.WRONG`: `envelope_contract` FAILED, `left: "WIDGET.NOT_FOUND" right: "WIDGET.WRONG"`.
- changing the expected kind to `InvalidInput`: FAILED on status `left: 404`.
- deleting `.routes(routes!(ready_route))`: first draft of the suite PASSED. That was a real coverage loss (the old test asserted `/ready`). Fixed by adding `present_paths`; rerun: `openapi_lists_ops_and_omits_absent ... FAILED`, `/ready missing from [...]`.

Added coverage (no old equivalent in the app): strict four-key envelope with `ok`/`data`/`error` consistency and version "1" for every case, HTTP status equals `ErrorKind::http_status_code`, five error keys, JSON content type, `x-request-id` stamped, `/health` liveness body, malformed JSON and wrong-shape bodies are 4xx on every op, unknown path is 404.

## Coverage loss and gaps (listed, not hidden)

1. Windows: `cli_keeps_unknown_envelope_content` and `response_decode_vector`
   used a TCP listener and ran on every host. `DaemonStub` is UDS only, so both
   are now `#[cfg(unix)]`. Lost on Windows until a TCP mode exists
   (`sc_transport::bind(Endpoint::Tcp)` supports it; not built).
2. `timed_out_vector` was not moved: it needs a "accept and never answer"
   reply and a client deadline. No such stub mode exists; adding one invites the
   timing the repo bans. Stays hand-rolled.
3. `store_conformance!` has no test inside sc-runtime. It names the template's
   `schema` crate API (`EngineStore`, `OpenConfig`, `RowRecord`, `StoreCode`,
   `TableName`, `MAX_PAIRING_ROWS`, `MAX_ROW_PAYLOAD_BYTES`), which is app code,
   not library code. It compiles only inside a generated app. A change to the
   template's schema crate silently breaks the library macro's consumers.
4. Postgres and MySQL variants (`store-postgres`, `store-mysql`, db answers
   other than sqlite) include the same `engine_store_contract.rs` file and
   were not converted or run: they need a live-database gate, a per-test
   database name and URL from the environment, which the `config: fn(&Path)`
   shape does not express. Only db=sqlite was generated and verified.
5. Per-op test granularity: `envelope_contract` is one test that stops at
   the first failing case. Per-op test names need `paste` or a proc macro.
6. Duplicated op list: sc-runtime has no runtime op registry, so the app lists
   its operations again in `cases`. A new route with no `cases` entry is not
   noticed. A cheap fix (not built): the harness reads `/openapi.json` and fails
   when a POST path has no case.
7. `absent_paths` under `general-db` off was verified passing but not
   mutation-tested (a mutation needs ungating the delete routes).
8. Not moved at all and not movable to sc-runtime: `application_storage.rs`
   (tests `sc-runtime-db-sqlite`, belongs in that crate; uses app
   `service::apply_sqlite_schema`), cross-adapter REST/CLI/MCP equality in
   `widget.rs` and `widget_mcp.rs` (app behavior), `pairing.rs` (template
   schema), observability tests, `config_failure.rs`, `logging_config.rs`.
   `widget.rs` still duplicates REST error-shape asserts (`assert_widget_error`)
   that `contract_suite!` now covers; they were kept because they compare REST
   to CLI output and the saving was not worth an unverifiable edit.

## What did not fit the design

- No proc macro was needed for the three macros. `macro_rules!` with a
  `{ path: expr }` brace form handles `#[cfg(..)]` on list entries (a bare `expr`
  entry was ambiguous with attributes: "local ambiguity" compile error).
- Names generated by the macro are fixed per module (`envelope_contract`, ...);
  consumers choose only the module name.
- Macro hygiene: `store: Store` did not resolve inside the macro's module; the
  caller must write `crate::Store`.
- Closures in `cases` need `serde_json::json!` in the consumer.

## Public items the design would add (owner approval needed, ADR-RUN-0024)

All behind `testing` (implies `test-util`; production builds leave both off):

- `sc_runtime::testing::`: `RouterHarness` (`start`, `keep`, `send`, `get`,
  `post_json`, `post_raw`), `HarnessResponse`, `block_on`, `temp_dir`, `Case`,
  `Expect`, `run_cases`, `check_case`, `check_health`, `check_openapi`,
  `check_malformed_bodies`, `check_unknown_path`, `DaemonStub`, `StubScript`,
  `RecordedRequest`.
- Re-exports that tie sc-runtime's semver to dependencies: `sc_command::{Envelope,
  ErrorKind}`, `axum::http::{Method, StatusCode}`, `tempfile::TempDir`.
- Macros at the crate root: `contract_suite!`, `store_conformance!`, and the
  hidden `__contract_expect!`.
- New optional dependencies: `tower` (util), `serde_json`, `hexide-testing`
  (tokio feature). `hexide-testing` is a workspace path crate with
  `publish = false` here; the task says 0.1 is on crates.io. The manifest uses
  `path` + `version = "0.1.0"`, which resolves either way; verify the published
  feature `tokio` exists before release.

No private production item was made public. One production-source change needs
an explicit NFR-RUN-0010 ruling: `DaemonBuilder::assemble_in_process` is
`pub(crate)` and `#[cfg(feature = "testing")]`. It is not a test variant of the
daemon (it calls the same `assemble` and `with_production_layers` as `run`, and
takes no lock) but it is a feature-gated entry point in `builder.rs`. If the owner
rejects any cfg-gated production method, the alternative is to make `assemble`
`pub(crate)` ungated and call it from `testing.rs`, which needs a visibility
change on private builder fields instead.

## Build time and CPU

All runs `-j4`, one shared scratch target dir, no loops.

- App `cargo test --workspace`, cold dependency tree: 38.8 s wall, 34.0 s user,
  8.9 s sys (110 percent CPU). After the edit, incremental: 10.9 s wall, 17.5 s
  user, 3.4 s sys. These are not like for like (cold vs warm); no cold after-run
  was done. The new dev-dependency cost is `tower` (already in the tree through
  axum), `serde_json`, `hexide-testing` (tiny). No measurable change expected.
- sc-runtime first build with `--features testing --test testing_support`: 17 s.
- The app's whole generic REST suite now runs in 0.01 s, with no process and no
  socket; the old DaemonFixture REST tests start a daemon thread and a UDS.

## Verdict

Measured, not argued: about 7 percent of one app's test code moved (204 of
2 802 in scope), of which the engine store contract is two thirds and is the
least honest fit (template-coupled). The REST contract macro adds more coverage
than it removes and is the strongest part of the design. The stub removes
hand-rolled HTTP plumbing but loses Windows. Most of an app's tests are app
behavior and cannot move.
