# Consumer testing spike 2 results

Branch `spike/consumer-testing-2` (cut from `origin/wave/phase-j-4`, wave branch untouched). Throwaway; no PR.

Question: on the wave-4 template, how much generic test code moves into sc-runtime test support, what coverage is lost, and does the saving justify the library code across all consumers?

Raw evidence is in `docs/plans/consumer-testing/spike2/` (full `cargo test` output with stderr before and after, mutation log, name lists, the template-test patch).

## Built (feature `test-util`, the existing one)

I used the existing `test-util` feature, not a new `testing` feature: the module `sc_runtime::testing` already lives behind it, and a second name would give two switches for one module. `test-util` now also pulls the optional deps `serde_json`, `tower`, `jsonschema` and `hexide-testing`.

| Item | File | Lines |
|---|---|---|
| `RouterHarness`, `HarnessResponse`, `block_on` (hidden) | `crates/sc-runtime/src/testing/harness.rs` | 227 |
| `Case`, `Expect`, `run_cases`, `check_*` | `.../testing/contract.rs` | 337 |
| `contract_suite!` | `.../testing/macros.rs` | 119 |
| `DaemonStub`, `StubScript`, `RecordedRequest` (UDS, TCP, never-answer) | `.../testing/stub.rs` | 242 |
| module wiring | `src/testing.rs` | +12 |
| builder: `assemble` and `with_production_layers` extracted from `run` | `src/builder.rs` | +91 / -22 |
| Cargo | `Cargo.toml` | +13 |
| library tests | `tests/testing_support.rs` | 160 |

**Ruling a, with a deviation to confirm.** Wave-4 `builder.rs` has no `assemble` function: the assembly was inline in `run_with_cleanup_and_bound`. I extracted one, `pub(crate)`, with no feature gate, and `run` now calls it too. The harness calls the same function and the same layers (`with_production_layers`: request timeout, host check, request id, metrics). No test-only method, no daemon variant, singleton untouched. To let `testing` read the builder, six `DaemonBuilder` fields became `pub(crate)`. This does change the production `run` path (behavior-preserving; all 78 sc-runtime unit tests and the lifecycle, signal and assembly suites pass), so it needs normal review. The harness has no Host check (no listener, no `allowed_hosts`).

**No axum or tempfile in the public API.** `HarnessResponse.status` is `u16` with a `header()` accessor; `DaemonStub`/`StubScript` take `&str` methods and `u16` statuses; `RouterHarness::send` is private. `contract_suite!` names `::sc_command::ErrorKind` (the consumer already depends on it).

**c.1 Operation registry.** Nothing was added to sc-command, and no new registry type. `Ops`/`Built`/`Surfaces` keep their names private (`Ops::names` is private), so they give no list. `RouterHarness::operations()` derives the list from the app's own served `/openapi.json` (every `POST /ops/<name>`), which is within ADR-RUN-0001 point 4. Gap: an op registered with `Surfaces::without_http` (MCP only) does not appear, so it is not forced to have a case.

**c.2 TCP mode.** `DaemonStub::start_tcp`, loopback, ephemeral port; `start` (UDS) is `cfg(unix)`. Run on macOS only; Windows was not run.

**c.3 Never-answer mode.** `StubScript::never(method, path)`: the handler records the request, then awaits `std::future::pending()`. No sleeps. The client's deadline is driven with tokio's paused clock (`#[tokio::test(start_paused = true)]`), so the test no longer waits the real 2 s. Caveat, stated plainly: under auto-advance the clock may jump before the stub accepts, so the timeout can be the connect timeout rather than the request timeout. Both map to `TRANSPORT.TIMED_OUT` and the only way the call can end is a deadline, so the assertion is invariant; the test does not prove the request reached the stub.

## Generation

The way template CI does it (`scripts/new_project.py` steps `cargo generate`, checkout patch, `sc-compose`), skipping the `just` recipes. Local rustfmt 1.9 fails the generator's `cargo fmt` step on every answer set (`failed to resolve mod view`, cfg-gated `mod view;` with no `view.rs`); I ignored that one step. Apps live outside the repo in the session scratchpad.

| App | Answers |
|---|---|
| `sup` (superset, built and run) | db=sqlite, mcp, cron, ui=web-desktop, mcp_app |
| `mcp` (built, run before and after) | db=none, mcp |
| `bare` (built, run before and after) | db=none, no mcp |
| `sqlt`, `pg`, `my`, `sqpg`, `sqmy`, `web` | generated, line-counted only |

Not built or run: Postgres and MySQL variants (no live database), the Tauri `-desktop` crate (excluded to keep CPU modest), Playwright and vitest.

## Test lines before and after (app-owned test code)

Method: all `tests/**`, `*_tests.rs`, `ui/test/**`, plus the inline test block in `daemon/src/ops.rs` (18 lines, removed).

| App | Before | After | Delta | Share |
|---|---|---|---|---|
| bare | 1 697 | 1 481 | -216 | 12.7% |
| mcp | 2 068 | 1 852 | -216 | 10.4% |
| sup (superset) | 4 118 | 3 902 | -216 | 5.2% |

The saving is the same 216 lines in every app because the test files are byte-identical across apps and `#[cfg(feature)]` handles the answers. Share falls as answers add app-specific tests.

By category, `sup`:

| Category | Before | After | Delta |
|---|---|---|---|
| REST response-schema test + ops registration tests -> `contract.rs` | 167 + 18 | 73 | -112 |
| `api_snapshots.rs` (description check moved) | 95 | 51 | -44 |
| Hand-rolled TCP servers (`transport_json.rs` 226 -> 198, `widget.rs` 278 -> 226) | 504 | 424 | -80 |
| Shared support `project.rs` (adds `harness()`, two `allow(dead_code)`) | 80 | 100 | +20 |
| Net | | | -216 |

## Per-answer census

Generic test lines each answer contributes, and what the approved items move.

| Answer | Test lines it contributes | Moved |
|---|---|---|
| any app (base) | `transport_json` 226, `widget.rs` 278 (db none/sqlite), `response_schema` 167, `api_snapshots` 95, ops tests 18, `project.rs` 80 | -216 (-165 where `widget.rs` is absent: postgres, mysql, sqlite-postgres, sqlite-mysql; derived, not run) |
| db=sqlite (and the other engines) | `application_storage` 114, `engine_store_contract` 133, `pairing` 508, `membership` 140, `tbls` 229, `store_helpers` 93, `membership_toml` 47 | 0 |
| mcp | `widget_mcp` 371 | 0 (cross-surface REST/CLI/MCP equality) |
| cron | cases inside `response_schema` (about 38 lines) vs about 28 in `contract.rs` | about -10, already inside the 216 |
| ui=web | `WidgetForm.test.ts` 24, `daemon.ts` 63, `parity.mjs` 40, `smoke.spec.ts` 17 | 0 |
| ui=web-desktop | `desktop.spec.ts` 93, `native-smoke.sh` 113, `bridge_parity.rs` 60, `parity.rs` 123 | 0 |
| mcp_app | `view.rs` 100, `view.spec.ts` 63, `view-host.html` 28 | 0 |

Why the UI answers move nothing: `parity.rs`/`parity.mjs` assert that HTTP, MCP and the UI client agree against a real daemon, `view.*` and `desktop.spec`/`bridge_parity` assert the served bundle and the Tauri bridge against a real daemon. A stub client cannot stand in for the thing they compare, and neither suite covers the TS side. `WidgetForm.test.ts` already uses `fakeClient` from sc-runtime-ui. `ui/test/daemon.ts` (63 lines, identical in both UI apps) is generic, but it needs an npm helper, which is not among the approved Rust items. I did not build it. This is the brief's "where the TS side can use a stub client": that case did not arise.

Over the twelve fixtures in `wizard/fixtures/`: eight have `widget.rs` (216 each) and four do not (165 each): 2 388 lines of generated test code across the fixture set. Only `sup`, `mcp` and `bare` were actually run.

Census context: about 3 400 of `sup`'s 4 100 test lines are verbatim template text (no app name inside). The approved items reach 216 of them (6%). The rest (observability adapter tests 547, `pairing` 508, `tbls` 229, `engine_store_contract` 133) test generated or schema code that is itself copied into every app, so moving the test without moving the code under test does not help.

## Assertions removed and their replacements

| Removed | Replacement |
|---|---|
| each route success response validates against its declared schema (7 `assert!`/`assert_eq!` in `response_schema.rs`) | `run_cases` validates every response with `jsonschema` against the served doc's `$ref` |
| invalid body gives `ok:false`, code `INPUT.INVALID`, schema-valid failure | `check_malformed_bodies` posts `false` to every op: `Expect::Err INPUT.INVALID`, `InvalidInput`, schema-valid. The oversized-name case stays as a case in `contract.rs` |
| `reference.is_string()` (op declares a response schema) | `check_schema` asserts it |
| route returns success status and `ok:true` | `check_case` (plus four-key envelope, version "1", request-id, content type, five error keys: new) |
| `ops_build_succeeds` | every harness start calls `RuntimeStores::new`, which fails on a duplicate op |
| `openapi_paths_omit_general_delete` | `absent_paths` under `cfg(not(general-db))`; ran green with `--no-default-features` |
| `no_empty_descriptions` for paths and schemas | `check_descriptions` on the served doc, runtime routes excepted. The MCP-tool half stays as `mcp_tools_are_described` (kept in the app) |
| `response_decode_vector` | same assertion over `DaemonStub::start_tcp` + `raw` |
| `timed_out_vector` | same assertion over `never`, paused clock |
| `cli_keeps_unknown_envelope_content` | same assertion over the stub, plus `requests().len() == 1`; `read_http_request` (34 lines) deleted |

## Lost or weakened coverage (listed, not hidden)

1. `assert_eq!(described["paths"], spec["paths"])` and the same for `components` (describe() equals the router-built doc): dropped. The committed-snapshot tests still compare `describe()` to the file, and the served doc is no longer compared to `describe()`.
2. The old test sent the failure bodies through a real daemon (listener, Host check, `DaemonFixture` client). The harness is in-process: no socket, no Host check, no lock.
3. A missing database used to make the test return silently. For Postgres/MySQL apps the new `harness()` panics when the database URL is unset. Better signal, but a CI behavior change, and not run here.
4. `[]` is only required to be a 4xx for ops whose request schema declares required fields: `cron.list` takes an empty struct and accepts `[]`, so the first draft of the suite failed on a legitimate app. The suite now skips it there.
5. MCP-only ops (no HTTP surface) are not found by `operations()`, so they need no case.
6. `absent_paths` has not been mutation-tested.
7. `engine_store_contract` (133) was not touched: it is already one file shared by the store crates, so a `store_conformance!` macro in the schema crate would save nothing.
8. The paused-clock timeout caveat above.
9. Windows, Postgres, MySQL, the TS tests: not run.

## Mutation checks (real runs; `spike2/mutations.txt`)

| Mutation | Result |
|---|---|
| case for `cron.list` removed | `op_coverage` FAILED: `operations without a case: ["cron.list"]` |
| a real new route `widget.peek` registered in the app with no case | `op_coverage` FAILED: `operations without a case: ["widget.peek"]` |
| expected code `WIDGET.WRONG` | `envelope_contract` FAILED: `left: "WIDGET.NOT_FOUND" right: "WIDGET.WRONG"` |
| expected kind `InvalidInput` | FAILED on status `left: 404 right: 400` |
| doc comment removed from `CreateWidget` | `descriptions_are_not_empty` FAILED: `missing description for /ops/widget.create` |
| `description` removed from `/ready` | FAILED: `missing description for /ready` (the first draft of `check_descriptions` skipped `/ready`; found while writing this and fixed) |
| `timed_out_vector`: stub answers instead of never answering | FAILED: `timeout: Object {}` |

## Real test output

All with `-j4`, stderr kept in the logs.

| App | Before | After |
|---|---|---|
| sup | 117 passed, 0 failed | 122 passed, 0 failed |
| mcp | 69 passed, 0 failed | 73 passed, 0 failed |
| bare | 67 passed, 0 failed | 71 passed, 0 failed |

Name diff for `sup`: removed `every_route_response_matches_declared_schema`, `no_empty_descriptions`, `ops::tests::ops_build_succeeds`; added `contract::{envelope_contract, op_coverage, health_is_liveness, openapi_omits_absent, malformed_bodies_are_client_errors, unknown_path_is_not_found, descriptions_are_not_empty}` and `mcp_tools_are_described`. Warm wall time for the whole workspace (desktop excluded): before 5.6 s, after 1.8 to 2.1 s, mostly the 2 s real timeout the paused clock removed (single runs, not a benchmark). The one `panicked` line in both logs is the existing observability test's intentional writer panic. `cargo clippy -p sup-daemon -p sup-cli --all-targets -- -D warnings`: clean. Library: `cargo clippy -p sc-runtime --all-targets` clean with and without `test-util`; `cargo test -p sc-runtime --features test-util`: 78 unit + all integration suites pass, including `testing_support` (12).

Environment note: the first baseline run had 4 failures in `store-sqlite` because the pinned `tbls` binary was not installed; `tools/tbls-install.py` fixed it, and the logs above are the clean runs.

## Library line cost

| | Lines |
|---|---|
| `testing/` source (about 190 are comments) | 925 |
| `builder.rs` net, `testing.rs`, `Cargo.toml` | +72, +12, +13 |
| Library total, excluding tests | about 1 020 |
| Library tests | 160 |
| Total with tests | about 1 180 |
| Template cost | `project.rs` +20 (already netted into -216) |

## Direct consumers (read only)

| Consumer | Replaceable by stub, harness, suite or hexide-testing | Lines |
|---|---|---|
| `sc-runtime-bd-example` (`~/github/sc-runtime-bd-example`, generated app, older template revision 5aa6a99) | `cli/tests/transport_json.rs` and `daemon/tests/api_snapshots.rs` are byte-identical to the template's, so the same -28 and -44 apply (matched by md5). `cli/tests/issue.rs` `cli_keeps_unknown_envelope_content` + `read_http_request` is the same pattern as `widget.rs` (-52 there, estimated here). `response_schema.rs` (102) is seeded from `issues.jsonl` and would become a cases list (estimate: about -50). Not converted. | about 170, of which 72 matched by identity |
| `sc-runtime-desktop` tests (`crates/sc-runtime-desktop/tests/bridge.rs`, 506) | The `http(router)` helper (15) plus `op_is_one_path_segment` (49, observes the request path: `DaemonStub::requests()`) and `probe_attaches_to_non_success_json_and_rejects_invalid_json` (46, scripted 503 body). Not converted. | about 60 (estimate) |
| `sc-transport` tests (`tests/client.rs` 310, `tests/common/mod.rs` 39) | Hand-rolled axum fixtures and raw listeners. Not replaceable in principle: the stub is built on `sc_transport::bind` and `Client`, so these tests would be circular, and they test framing the stub never produces (reset mid-body, stale sockets). | 0 |
| `sc-cron` (`sc-cron/src/tests`, `sc-cron-sqlite-tests`) | No network fixtures. | 0 |
| `beads-cache` (`~/github/beads-cache`) | Uses `sc_command::Envelope`/`ErrorKind` to parse CLI output only; no stub, listener or router. | 0 |
| `btit` | `~/github/btit` does not exist and I found no other copy under `~/` to depth 3. Not measured. | not measured |

## Model

- Per generated app: 216 lines (165 without `widget.rs`), 5 to 13 percent of the app's tests today, constant in size.
- Across current consumers: the template (counted once, as source), `sc-runtime-bd-example` (about 170, partly estimated) and `sc-runtime-desktop` (about 60, estimate): about 450 lines against about 1 180 library lines. btit is unknown.
- Break-even by lines: 1 180 / 216 = 5.5, so the 6th generated app; excluding the library's own tests, 1 020 / 216 = 4.7, so the 5th. Today the known consumers cover about 38% of the library cost.
- Countermetric: assertions that must keep running. Moving a test must not lower the count of distinct assertions. Replaced: all except items 1 and 2 above. The suite adds about 25 assertions in `check_case` and friends that the app did not have (strict envelope keys, version, request-id, content type, status equals kind, op coverage). Lost: the `describe() == router doc` pair, and transport realism for REST failure bodies. No other assertion was removed.

Lines are a weak currency here. The 216 lines are not cheap to keep as copies: the files are verbatim in every app, so a fix to them is a template change plus an upgrade merge in every app. A library fix is one release. That is the case for the library, and the line count does not show it.

## Recommendation

The measured line saving alone does not justify 1 180 library lines yet: 216 lines per app and about 450 over the consumers that exist today pays back at the 5th or 6th generated app, not before.

I would proceed, but only with the subset that earns its place on more than line count:

1. `RouterHarness` + `contract_suite!` (with the OpenAPI-derived op list). It is the only part that adds coverage no consumer has: strict envelope, request-id, status-equals-kind, schema validation of failures, and a new route without a case fails. Seven mutations were caught, including a real new route.
2. `DaemonStub` with TCP and never-answer. It deletes three hand-rolled servers (about 120 lines of TCP plumbing per app, `read_http_request` among them), restores the two Windows-capable tests, and removes a real 2 s wait. It also serves `sc-runtime-bd-example` and `sc-runtime-desktop`.

Do not write records for anything else. The template's real bulk (observability adapter tests, `pairing`, `tbls`, store contract: about 3 400 verbatim lines) is untouched by this design; reducing it means moving the code under test, which is a different decision. The UI answers got nothing from stubs.

Open items before records, for the owner: (1) review the `run` refactor in `builder.rs`; (2) `hexide-testing` is `publish = false` and is now an optional normal dependency of `sc-runtime` under `test-util`, which blocks publishing `sc-runtime` until hexide-testing is published or the dependency is made a dev-dependency only (that would stop `hexide_testing::await_guarded` in `RouterHarness::send`; a plain `tokio::time::timeout` would do instead); (3) decide the Postgres/MySQL skip-versus-fail behavior in `harness()`.
