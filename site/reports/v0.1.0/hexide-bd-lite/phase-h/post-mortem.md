# Review Complete

Generated: 2026-12-07T20:14:53Z
Phase/Task: h / run-phase-h.6
Branch: `integrate/phase-h`
Reviewed Commit: `b873f4d603437493ed06e938bf9af2c49a9f67b4`
Verdict: **FAIL**

## Machine Status (JSON)
```json
{
  "phase": "h",
  "task": "run-phase-h.6",
  "branch": "integrate/phase-h",
  "commit": "b873f4d603437493ed06e938bf9af2c49a9f67b4",
  "verdict": "FAIL",
  "integration_review": "integration_review_failed",
  "integration_commit": "b873f4d603437493ed06e938bf9af2c49a9f67b4",
  "post_mortem_jev": {"status":"not_applicable"},
  "post_mortem_counts": {"justified_nonfix":133,"total":274,"unresolved":29,"verified_fixed":112},
  "findings": {
    "blocking": 0,
    "important": 0,
    "minor": 0
  }
}
```

## Findings
No new code findings: this was post-mortem evidence reconciliation with no new review sweep (apyr). 29 carried findings are unresolved; exact missing evidence is listed below and goes to the task assigner for routing.

## Integration Post-Mortem
Outcome: **integration_review_failed**
Verified integration head: `b873f4d603437493ed06e938bf9af2c49a9f67b4`
Counts: {"justified_nonfix":133,"total":274,"unresolved":29,"verified_fixed":112}
JEV execution: {"status":"not_applicable"}
### Inventory

Inventory total **274** = **112 verified fixed + 133 justified non-fix + 29 unresolved**. Source: `bd list --all` (2,794 beads) union of the 215 QA finding beads `run-{qg3t,3f8d,49h5,faw6,phase-h.11}.wave_end-quality_wave_review-f<n>` and the 274 beads labelled `phase-h`+`stage:finding` (59 non-QA, Hexide-filed, one is the open tooling bead run-phase-h.9.28). The earlier 216 older non-wave findings I once mentioned are other phases and are NOT in this inventory.

| Group | verified | justified_nonfix | unresolved |
| --- | --- | --- | --- |
| wave 1 | 24 | 27 | 9 |
| wave 2 | 19 | 17 | 5 |
| wave 3 | 16 | 16 | 9 |
| wave 4 | 9 | 29 | 3 |
| wave 5 | 0 | 30 | 2 |
| Hexide findings | 44 | 14 | 1 |

Method: eight read-only hexide-bd-reviewer readers, one disjoint packet each, read the CURRENT source at the frozen commit and the bead resolution; no builds, tests or lint (one reader ran `rustfmt --check` on one file for wave-5 f25). Verifier tallies in their own summaries were wrong twice (wave 1b, wave 4); the counts above are from the rows below. JEV was NOT run (see Notes).

### Unresolved (exact missing evidence goes to the task assigner; no finding beads filed)

- **qg3t-f12**: sc-lint.toml:139-142 still excludes deleted async_impl/* and blocking/conformance.rs; async/ and sync/ wrappers not excluded. Fix PR #315 (af3a26d) not an ancestor of HEAD
- **qg3t-f28**: Dependents-empty rejection is recorded (sqlx toml:8 notes). forbidden_edges = [] (:20) and no sqlx-crate tree gate remain; sc-lint.toml:203 gates only the sqlite crate
- **qg3t-f30**: scripts/check_crate_budgets.py:20 fails on a missing crate. The sqlite special case from plan['budget'] (:15-17) remains, so "one table" is not done, and the finding named frozen/optimal unread
- **qg3t-f8**: bd run-qg3t has no requirements list; qg3t.1-.8 show none of REQ-STO-0002/0004, REQ-DBSQ-0021/22, NFR-RUN-0102, so "already traced" is not shown
- **qg3t-f9**: SQL-text tests mysql.rs:133, postgres.rs:123; pool_deadline.rs:45,75; common.rs:103 conflict test. Cargo-tree gate (no sqlx-sqlite/libsqlite3-sys) absent; criterion unchecked at requirements.md:42
- **qg3t-f32**: sc-lint.toml:139-142 still lists the nonexistent async_impl/ and blocking/ conformance paths. No crates/sc-storage/src/async_impl dir exists. Fix 0d008b8 only touched docs/api/*.txt. bf6e55c removed them, then 1173933 reverted that.
- **qg3t-f38**: sqlx common.rs:33-38 gives every error code "STO.SQLX" and recovery "Inspect the database failure.". It builds the message with e.to_string() and never calls with_source (grep: no with_source in the sqlx crate).
- **qg3t-f39**: common.rs:16-17 now maps Closed and Timeout for both engines through one driver(). No contract table was found in docs/sc-storage/requirements.md or in sc-storage conformance. SchemaMismatch is still sqlite-only.
- **qg3t-f55**: adapter.rs:~42 now returns the closure error (`let _ = rollback()`). The "add events" half is absent: there is no tracing dependency in the sqlx Cargo.toml and the rollback failure is silently dropped. No record declines it.
- **3f8d-f11**: REQ-STO-0103:163 states the ASCII LIKE rule; the :179 amendment allows the MySQL collation. A grep of sqlx/storage docs and architecture.md finds no MySQL 8.0 minimum
- **3f8d-f24**: common.rs and mysql.rs:11-12 now use SQLSTATE (40001 conflict). Lock-wait 1205 (HY000) is not classified, and the tests still use a hand-built CodedError
- **3f8d-f28**: spec.rs:44-56 builds ProcessSpec directly, but invoker.rs:47 still calls `JobKind::new($kind).unwrap()` on every `kind()` call; no const kind names
- **3f8d-f33**: `Captured.outcome` is a Result (process.rs:26-30), so the Option fields are gone; the `JobKind::new("process").unwrap()` pattern remains (invoker.rs:47)
- **3f8d-f40**: The cited REQ-INV-0007 says nothing about waiting for output EOF; REQ-INV-0003 says keep draining "until the child exits"; process.rs:49-70 waits for pipe EOF
- **49h5-f19**: Timeout bound at `crates/sc-invoke/src/spec.rs:65`, `crates/monty-invoke/src/engine.rs:31` and `crates/sc-cron/src/lib.rs:235`. 4096 truncation at `sc-invoke/src/lib.rs:66`, `monty-invoke/src/lib.rs:102` and `sc-cron/src/lib.rs:339`. Commit 2509ea3 restored the add-time copy
- **49h5-f20**: `template/workspace.template.toml:24-26` still has `version = "0.5.0"` for the three publish=false crates. No closure
- **49h5-f24**: The error text reads "row name mismatch" (`crates/sc-cron/src/lib.rs:120`). The id removal was measured at +8 lines and dropped. grep of `docs/sc-cron/*.md` for scan-all rationale found nothing
- **49h5-f27**: Same as f19: the timeout bound is still hand-coded in three crates. The newtype was rejected, so the duplication persists
- **49h5-f30**: `Activity::try_enter` and `enter` are split and `LimitReached` is returned. `crates/monty-invoke/src/async/mod.rs:10` still runs `JobKind::new("monty").expect(...)` on every `kind()` call
- **49h5-f38**: The cache and compile-errors parts follow REQ-MINV-0002. No max source length or compile-outside-lock was addressed or rejected
- **49h5-f40**: `crates/sc-cron/src/lib.rs:485-486` logs the `JoinError`. Emit failures are still dropped (`:410` `let _ = log.emit`). `run_loop` still selects every row (`:457`)
- **49h5-f41**: `ruff format` cannot be run. The lines I read at `tests/unit/generation/test_cron_environment.py:90-93` and `test_runtime_ecosystem_upgrade.py:393-418` look formatted
- **49h5-f7**: `cargo fmt` cannot be run. `crates/sc-cron/src/result_write_tests.rs:65-73` has multi-statement lines and lines over 100 columns. Whether rustfmt tolerates them is unproven
- **faw6-f12**: ADR-0015 amended on develop. But `site/index.html:19` links only `benchmark-monty`; `site/reports/benchmark-hook` and `benchmark-sqlite` exist unlinked
- **faw6-f18**: `lib.rs:337-340` truncates `last_error` to 4096. But `lib.rs:359` logs the untruncated `result`; `log_result` emits `error` and `output` unbounded (`lib.rs:395-404`)
- **faw6-f23**: Wrapper is deleted and the clean-tree check is at `check_benchmark_tag.py:110-122`. But `docs/development/sc-publish.md:137,144` still name `site/reports/benchmark-monty/`
- **phase-h.11-f18**: evidence.py:116-120 render() is status-aware and escapes the error. publish.py:31 still does payload["commits"]["sc-runtime"] before the FAIL path, so a missing commits key raises KeyError
- **phase-h.11-f30**: hook/campaign.py:21-22 still has two adjacent `from source_state import` lines. ruff.toml is format-only, and 14a09ff is an ancestor
- **phase-h.9.28**: bead open; hexide-bd formula cannot pour an empty fix-only wave; arch-ai acceptance as upstream follow-up recorded; no fix or deferral authorization beyond that


### Repeated finding families, root cause, smallest prevention
1. **Records fixes live only on develop, not in the frozen integration tree.** Waves 1-4 readers found PR #316 (aa07b3c, f38e16f, 4cc717f, aba1722, 573b579, aa238a6) and PR #315 (af3a26d) are not ancestors of b873f4d, so `docs/architecture.md`, `docs/sc-cron/requirements.md` and `sc-lint.toml` in this tree still read stale (for example architecture.md:2723, REQ-CRON-0110/0111, sc-lint.toml:139-142). Readers checked those records on `origin/develop` (bd90c29) instead. Root cause: integrate/phase-h was not merged with develop after #316 merged. Smallest prevention: merge origin/develop into integrate/phase-h before the final verification so the frozen tree carries the records. Owner: apyr/lead. Target: integrate/phase-h. No new process.
2. **Closed as fixed with only part of the remedy delivered** (qg3t f9, f28, f30, f38, f39, f55; 3f8d f28, f33, f40; 49h5 f24, f30, f38, f40; faw6 f12, f18, f23; wave-5 f18, f30). Root cause: acceptance was recorded against a fix bead, not against every half of the finding, and the halves not done were never rejected on record. Smallest prevention: when a fix bead covers part of a finding, the triage close reason names the halves not done as declined (with reason) or the finding stays open. Owner: pyr (triage). Target: the close reason text; no new artifact.
3. **Wrong fix-bead citation.** qg3t f5, f6, f12, f16, f27, f30 cite run-3f8d.5, whose scope was narrowed to API snapshots; readers verified the work against source and found it elsewhere. no_systemic_followup beyond owner awareness.
4. **Mechanical formatting claimed with no receipt** (49h5 f7 cargo fmt, f41 ruff format; wave-5 f30). Smallest prevention: pyr's final combined pass at the final SHA records `cargo fmt --check` and `ruff format --check` results. Owner: pyr. Target: the final-pass evidence on the wave bead.
5. **Duplicated bounds left in place** (timeout 1 ms to 24 h in sc-cron, sc-invoke and monty-invoke; 4096-byte truncation in three crates; 49h5 f19 and f27) after rejections that cite intent.md:54 (no new public item). This is a recorded owner decision, not a defect: no_systemic_followup.

### One row per finding

| bead | recorded disposition (reader) | integration evidence | result |
| --- | --- | --- | --- |
| qg3t-f1 | records PR covers | docs/architecture.md:2981,3059,3139,3195 still "Proposed" at HEAD; origin/develop has 0023/0025/0026 Active (PR #316 SHAs in origin/develop, not in HEAD). Rand ruling named | justified_nonfix |
| qg3t-f2 | records PR covers | HEAD lacks it; origin/develop ADR-0012 (arch.md:2697-2703) and ADR-0301 point 1 (:2193) amended 2026-12-07; sqlx crate Active-recorded | justified_nonfix |
| qg3t-f3 | records PR covers | origin/develop ADR-0301 amended (:1886-1973, :2193 store-* sqlx rows). pyr's "generated-project check" gap stays conditional on ADR text, now amended | justified_nonfix |
| qg3t-f4 | records PR covers | new crate=ADR-0023, sync/async=0023 pt4/0026, cron=0025 (Active on develop); budget gate = intent H7/NFR-RUN-0102 (requirements.md:4718), no ADR | justified_nonfix |
| qg3t-f5 | fixed in source | grep block_on crates/sc-storage/src: 0 hits at HEAD. Note: .5 bead scope was only API snapshots; the fix came through other beads | verified |
| qg3t-f6 | fixed in source | tests/unit/test_production_tool_boundary.py:24-41 RELEASE/FEATURES hold sc-storage(sync), sqlx(postgres,mysql), sc-invoke; no sc-cron-commands/blocking | verified |
| qg3t-f7 | fixed in source | docs/api/sc-storage.txt:46-48 lists Reader/Writer/Transactional suites; sqlite snapshot has no blocking/StorageQuery | verified |
| qg3t-f8 | ceremony close unsupported | bd run-qg3t has no requirements list; qg3t.1-.8 show none of REQ-STO-0002/0004, REQ-DBSQ-0021/22, NFR-RUN-0102, so "already traced" is not shown | unresolved |
| qg3t-f9 | partly fixed | SQL-text tests mysql.rs:133, postgres.rs:123; pool_deadline.rs:45,75; common.rs:103 conflict test. Cargo-tree gate (no sqlx-sqlite/libsqlite3-sys) absent; criterion unchecked at requirements.md:42 | unresolved |
| qg3t-f10 | Rand ruling | Ruling 01M98R821AY72KK69W59D1FTV9 named; Proposed REQ status needs no code; records not binding per architecture.md:27 | justified_nonfix |
| qg3t-f11 | fixed in source | src/async/conformance.rs (9 lines) and src/sync/conformance.rs (11 lines) hold the feature wrappers; src/conformance.rs:173,407 is the shared macro suite | verified |
| qg3t-f12 | not fixed at HEAD | sc-lint.toml:139-142 still excludes deleted async_impl/* and blocking/conformance.rs; async/ and sync/ wrappers not excluded. Fix PR #315 (af3a26d) not an ancestor of HEAD | unresolved |
| qg3t-f13 | fixed in source | tests/postgres.rs:120-135 and mysql.rs:108-131 give a named skip or failure with REQUIRE_*; store-postgres.yml:69,99 and store-mysql.yml:68 run the crate tests with REQUIRE_*=1 | verified |
| qg3t-f14 | fixed in source | conformance.rs:349-359 pins the closure error (STO.INVALID, Other, not retryable); sqlx adapter.rs:49-52 returns the producer error as is | verified |
| qg3t-f15 | fixed in source | mysql.rs:11-12 CONFLICTS=["40001"] with a SQLSTATE comment; postgres.rs:11 ["40001","40P01"]; common.rs:103-114 tests both | verified |
| qg3t-f16 | fixed in source | grep sc-cron-commands/blocking_conformance in tests, tools, scripts, boundaries, Justfile: 0 hits; tests/contracts/phase-c is gone; sqlite Cargo.toml has no blocking target | verified |
| qg3t-f17 | rejection holds | intent.md:27 H3 keeps sc-cron; crates/sc-cron exists; template daemon Cargo.toml:16-19 wires the cron feature | justified_nonfix |
| qg3t-f18 | ceremony holds | plan.toml:62-65 sqlx target 660, frozen; sc-lint.toml:31 crate-budgets gate runs it. I did not recount 593 | justified_nonfix |
| qg3t-f19 | owner gate holds | crates/sc-storage/Cargo.toml:11,20 git-pinned dep; bd run-phase-h.10 is open and owns the publish gate, with acceptance stated | justified_nonfix |
| qg3t-f20 | rejection holds | sc-storage error.rs:87-95 retry keeps the error and error.rs:108 prints once; no record requires per-kind codes | justified_nonfix |
| qg3t-f21 | reversed by later bead | Redaction was moved into driver() in 1d706e0, then removed by 4ba5379 (run-3f8d.30: adapter gets application pools, never a URL). common.rs:28 is raw to_string; template redacts connect/migrate errors (store-postgres:252,261) | justified_nonfix |
| qg3t-f22 | fixed in source | The cron placeholder (cargo-generate.toml:34) is wired: daemon Cargo.toml:16-34 has an optional sc-cron dep; cli lib.rs:328 uses CRON_* paths; new_project.py:393 fails loudly on cron without SQLite | verified |
| qg3t-f23 | fixed in source | CHANGELOG.md:12-30 has Breaking entries: sc-cron-commands removed, trait families removed, blocking->sync; README.md:15 lists the new sqlx crate | verified |
| qg3t-f24 | rejection holds | adapter.rs:149 still generic "unsupported database column type"; no record requires the column name (not rechecked beyond that) | justified_nonfix |
| qg3t-f25 | rejection holds | postgres and mysql features both enable tls-rustls-ring-webpki (Cargo.toml:15-16), so TLS features are now consistent; schema-qualified tables are not recorded | justified_nonfix |
| qg3t-f26 | fixed in source | template/crates/schema/src/lib.rs:272-279 is the one map_storage_error; store-sqlite lib.rs:313-317 tests kind/retryable mapping; storage() accessors at store-postgres:56 and store-mysql:65 | verified |
| qg3t-f27 | fixed in source | boundaries/sc-storage/sc-storage.toml:19 allowed_dependents includes sc-runtime-db-sqlx | verified |
| qg3t-f28 | partly fixed | Dependents-empty rejection is recorded (sqlx toml:8 notes). forbidden_edges = [] (:20) and no sqlx-crate tree gate remain; sc-lint.toml:203 gates only the sqlite crate | unresolved |
| qg3t-f29 | fixed in source | sqlx common.rs:2-33 holds the only driver classification; the store-mysql from_driver/transient code is gone (only a doc comment at store-mysql:281 remains) | verified |
| qg3t-f30 | partly fixed | scripts/check_crate_budgets.py:20 fails on a missing crate. The sqlite special case from plan['budget'] (:15-17) remains, so "one table" is not done, and the finding named frozen/optimal unread | unresolved |
| qg3t-f31 | fix verified | crates/sc-storage/src/conformance.rs has no DDL consts; the per-engine CREATE TABLE lists live in crates/sc-runtime-db-sqlx/tests/{mysql,postgres}.rs:8-14. Grep of sc-storage found none. | verified |
| qg3t-f32 | fix not applied | sc-lint.toml:139-142 still lists the nonexistent async_impl/ and blocking/ conformance paths. No crates/sc-storage/src/async_impl dir exists. Fix 0d008b8 only touched docs/api/*.txt. bf6e55c removed them, then 1173933 reverted tha | unresolved |
| qg3t-f33 | rejected, no defect | crates/sc-runtime-db-sqlx/Cargo.toml:15-18: engine and TLS features are opt-in per engine, default is postgres. The packet cites no record requiring reshaping. | justified_nonfix |
| qg3t-f34 | architect ruling | template/crates/store-mysql/src/lib.rs:65 `storage()` is still pub; its only caller is the test at :569. pyr cites the run-lgn5 ruling as authorization and it is accepted. | justified_nonfix |
| qg3t-f35 | fix verified | adapter.rs:~42 (in the adapter_traits macro): `let _ = tx.tx.rollback()` then `Err(error)`, so the producer error is returned. text_columns stays per-op, which pyr rejected under f54. | verified |
| qg3t-f36 | fix verified | sc-storage/src/query.rs:11 defines `enum Op`. adapter.rs filter() matches Op exhaustively with no unknown-operator arm. | verified |
| qg3t-f37 | fix verified | sc-storage/src/lib.rs:12 `StorageRow::check()` and `values()` are the shared validation. sqlx common.rs has no row-description consts or row_type. | verified |
| qg3t-f38 | partly unfixed | sqlx common.rs:33-38 gives every error code "STO.SQLX" and recovery "Inspect the database failure.". It builds the message with e.to_string() and never calls with_source (grep: no with_source in the sqlx crate). | unresolved |
| qg3t-f39 | partly unfixed | common.rs:16-17 now maps Closed and Timeout for both engines through one driver(). No contract table was found in docs/sc-storage/requirements.md or in sc-storage conformance. SchemaMismatch is still sqlite-only. | unresolved |
| qg3t-f40 | rejected, factual | The traits are pub (ports/body.rs:12,16) and implemented only by SqliteTx. raw_guard.rs is private (pub(crate)) and tested at :~106 against the ESCAPES list. | justified_nonfix |
| qg3t-f41 | fix verified | adapter.rs Writer::upsert calls r.values() once and runs a single upsert statement through insert_with_mode(upsert=true). The encode-decode-encode round trip is gone. | verified |
| qg3t-f42 | rejected, factual | sql/raw_guard.rs:~91 test authorizer_is_cleared_after_success_error_and_recovered_panic covers success, error and panic. Guard restores the flag on Drop. | justified_nonfix |
| qg3t-f43 | fix verified | adapter.rs decode loops over T::COLUMNS.len(). sc-storage lib.rs key_values uses position().and_then().ok_or_else(). No unwrap or unreachable in sqlx production code. | verified |
| qg3t-f44 | fix verified | sqlite error.rs failure() computes recovery once and the sites call .with_source(error) (:125,:146,:150). Display lives in sc-storage error.rs:100. There is no CODE_OPEN reuse in invalid(). | verified |
| qg3t-f45 | rejected, doc-only | Docs-only request with no defect shown; sc-storage async/mod.rs already documents Transactional replay semantics. | justified_nonfix |
| qg3t-f46 | rejected, pinned | sqlite reader_pool.rs:130-136 Deref/DerefMut is copied code. docs/sc-runtime-db-sqlite/architecture.md:11-15 pins copied code under REQ-DBSQ-0023. | justified_nonfix |
| qg3t-f47 | rejected, pinned | copied/writer_mod.rs:83 `Mutex<Option<Instant>>` is copied code. Same REQ-DBSQ-0023 pin in architecture.md:11-15. | justified_nonfix |
| qg3t-f48 | rejected, unmeasured | NFR-RUN-0101 exists (docs/requirements.md:4642) and the H6 benchmark is its gate (intent.md:30). The packet cites no measurement for the copy claim. | justified_nonfix |
| qg3t-f49 | rejected, consumer-owned | The template stores set only acquire_timeout (store-postgres/src/lib.rs:~246). No record requires further pool timeouts. Pool config is consumer-owned. | justified_nonfix |
| qg3t-f50 | rejected, factual | sqlx mysql.rs:12 `CONFLICTS = ["40001"]`; there is no 1205 or 1213 anywhere. Grep of crates/sc-runtime-db-sqlx/src found no deadline code, and no record requires one. | justified_nonfix |
| qg3t-f51 | rejected, record-limited | sc-storage error.rs retry() bounds at 5 attempts, which is the only bound REQ-STO-0104 states. The 0104 text I read does not mention backoff. | justified_nonfix |
| qg3t-f52 | rejected, consumer choice | Template open() (store-postgres/src/lib.rs:243) validates only the URL scheme. pyr and blastr both ruled TLS a document-only user decision. | justified_nonfix |
| qg3t-f53 | rejected, caller limit | sc-storage query.rs `Query::limit` exists, and the Query API has no cap. The unbounded IN list is not addressed. | justified_nonfix |
| qg3t-f54 | rejected, design | adapter.rs select/count/delete call text_columns per op by design. The "live regression evidence run-qg3t.6" cited by pyr could not be checked in source. | justified_nonfix |
| qg3t-f55 | half fixed | adapter.rs:~42 now returns the closure error (`let _ = rollback()`). The "add events" half is absent: there is no tracing dependency in the sqlx Cargo.toml and the rollback failure is silently dropped. No record declines it. | unresolved |
| qg3t-f56 | fix moved to template | sqlx common.rs:36 is not redacted. Template store-postgres/mysql open() paths wrap connect and migrate errors in schema::redact_url_credentials (schema/src/lib.rs:491). map_storage_error does not redact. | verified |
| qg3t-f57 | fix verified | common.rs:36 has one retryable predicate, `conflict // unavailable`. The unavailable codes are tested at :~66. | verified |
| qg3t-f58 | rejected, factual | The template stores have no non-test close() (store-postgres/src/lib.rs:392 is test-only). sqlx pools release connections when dropped; the packet gives no record requiring close(). | justified_nonfix |
| qg3t-f59 | fix verified | tests/unit/ci/test_build_cache.py:128 is now `for selector in ("owned-process-windows",):`. The diff from 4638b18 shows the reformat. The fix came in 361b71d, not the cited 0d008b8. | verified |
| qg3t-f60 | fix verified | The conformance suite is split into writer_cases, reader_cases, transaction_cases and retry_cases. `run_suite` (conformance.rs:407-418) is now a 4-call dispatcher. | verified |
| 3f8d-f1 | Records PR merged | origin/develop architecture.md:3088 and 3170 show ADR-0023 and 0025 Active (0025 at :3170); frozen tree still Proposed | verified |
| 3f8d-f2 | Records PR merged | origin/develop architecture.md ADR-0023 (:3088) and ADR-0026 (:3228) Active; frozen tree Proposed | verified |
| 3f8d-f3 | Records PR merged | origin/develop ADR-0012 point 1 now "only workspace dependency is sc-storage"; point 2 names sc-runtime-db-sqlx as adapter; Active | verified |
| 3f8d-f4 | Records PR merged | origin/develop ADR-0012 point 1: "Template store-sqlite depends on it and on sc-storage, not sqlx" | verified |
| 3f8d-f5 | Records PR merged | origin/develop architecture.md:1886-1897 ADR-0301 "Amended 2026-12-07" to the phase-h design; Active | verified |
| 3f8d-f6 | Records PR merged | origin/develop architecture.md:136-137 has `sc-invoke` and `monty-invoke` rows citing ADR-RUN-0025 | verified |
| 3f8d-f7 | Test added | crates/sc-invoke/tests/contract.rs:385-428: cancel and 1 ms timeout via public invoke(); asserts streams EOF and `!exists(child)`, per the REQ-INV-0007 amendment | verified |
| 3f8d-f8 | Records PR merged | origin/develop REQ-DBSQ-0021 lists SqliteTx/SqlReader/SqlWriter/sync; lib.rs:39-42 matches | verified |
| 3f8d-f9 | Records PR merged | origin/develop docs/sc-runtime-db-sqlite/architecture.md:17-21 uses Reader/Writer/Tx and SqlReader; "amended 2026-12-07" at :52 | verified |
| 3f8d-f10 | Ceremony rejection | The ceremony-screen reject is recorded in the packet; the remedy only adds a list that gates nothing. I did not recheck that no gate consumes it | justified_nonfix |
| 3f8d-f11 | Partly rejected | REQ-STO-0103:163 states the ASCII LIKE rule; the :179 amendment allows the MySQL collation. A grep of sqlx/storage docs and architecture.md finds no MySQL 8.0 minimum | unresolved |
| 3f8d-f12 | Records PR merged | origin/develop sqlx requirements use Reader/Transactional; REQ-DBSX-0003 marked "(withdrawn)"; the `Storage<T>` text left in a definitions line sits under that withdrawn REQ | verified |
| 3f8d-f13 | Fails by design | scripts/check_crate_budgets.py:19-24 reports "missing from line-count results" for any planned crate absent from the line counts; fail-closed claim holds | justified_nonfix |
| 3f8d-f14 | Files deleted | `find template -name sqlx.toml` is empty; no sqlx-toml feature in any Cargo.toml; the db-prepare grep only partly checked (the first-run glob error masked part of that command's output) | verified |
| 3f8d-f15 | Records PR merged | The remedy was to merge #316, and the ADRs are Active on develop. REQ-INV/STO/DBSQ records still read Proposed, as sc-cron's do | verified |
| 3f8d-f16 | Mostly fixed | sc-invoke Cargo.toml: net only in dev-deps; process.rs:224 uses resolve_program("python3"); `UnknownKind` is used by sc-cron lib.rs:233; Panicked reserved by REQ-INV-0006 | verified |
| 3f8d-f17 | No record requires | REQ-INV-0006 requires only a kind and message of at most 4096 bytes; no record asks for codes, `kinds()` or recovery text | justified_nonfix |
| 3f8d-f18 | No record requires | grep of docs/sc-invoke for non_exhaustive finds none | justified_nonfix |
| 3f8d-f19 | Fixed by record | MAX_OUTPUT_BYTES is a named public const (lib.rs:80); REQ-INV-0003 fixes 65,536 and REQ-INV-0007 fixes the 5 s wait; no record asks for configurability | justified_nonfix |
| 3f8d-f20 | Partly covered | Template stores now share schema helpers (schema lib.rs:547-602); the EngineStore taxonomy is deliberately left (ceremony remainder) | verified |
| 3f8d-f21 | Documented, rejected | crates/sc-invoke/README.md:33 and :46 state the Unix setsid limit and that Windows is not verified | justified_nonfix |
| 3f8d-f22 | Same as f11 | REQ-STO-0103:163,179 admit "MySQL with explicit case-insensitive collation"; mysql.rs:36 uses utf8mb4_0900_as_ci; I could not read ruling 01M97TP7FC2252RVFT7XXWC26D | justified_nonfix |
| 3f8d-f23 | Bridge error fixed | sc-runtime-db-sqlite ports/async.rs:26-27 maps both failures to closed(); test at :84-91 checks CODE_CHANNEL_CLOSED | verified |
| 3f8d-f24 | Partly fixed | common.rs and mysql.rs:11-12 now use SQLSTATE (40001 conflict). Lock-wait 1205 (HY000) is not classified, and the tests still use a hand-built CodedError | unresolved |
| 3f8d-f25 | Duplicate removed | No `redact` in crates/sc-runtime-db-sqlx/src; the single owner is schema `redact_url_credentials` (lib.rs:491) | verified |
| 3f8d-f26 | Helpers moved | store-mysql read_rows/write_rows call schema::check_read_limit, widget_record_from_columns and widget_from_payload; engine-specific check_column_limits stays in mysql; `#[cfg(test)] pool` field remains | verified |
| 3f8d-f27 | Features trimmed | sc-invoke Cargo.toml production tokio has macros, process, io-util, sync, time; rt-multi-thread and net are dev-only; tokio-util has default features | verified |
| 3f8d-f28 | Half fixed | spec.rs:44-56 builds ProcessSpec directly, but invoker.rs:47 still calls `JobKind::new($kind).unwrap()` on every `kind()` call; no const kind names | unresolved |
| 3f8d-f29 | Ruling cited | plan.toml:57 cites "Rand 2026-12-07 (Option 2)" and cap = optimal + 15%; the beads-memory record is not checkable here | justified_nonfix |
| 3f8d-f30 | Same as f17 | Rejection holds for f17. The current_dir claim is only partly true: spec.rs:75-77 still maps current_dir() failure to InvalidSpec when argv[0] is absolute and cwd is unset | justified_nonfix |
| 3f8d-f31 | No record requires | REQ-STO has no sub-code requirement; error.rs `invalid` is a single STO.INVALID by design | justified_nonfix |
| 3f8d-f32 | Panicked reserved | REQ-INV-0006 "Panicked reserved for Monty (REQ-MINV-0001)" and "ProcessInvoker MUST NOT return Panicked" | justified_nonfix |
| 3f8d-f33 | Half fixed | `Captured.outcome` is a Result (process.rs:26-30), so the Option fields are gone; the `JobKind::new("process").unwrap()` pattern remains (invoker.rs:47) | unresolved |
| 3f8d-f34 | Null result | spec.rs:25-39 has one shared `validate`; timeout and env are checked once in execute() (spec.rs:63-72); no further re-check found | justified_nonfix |
| 3f8d-f35 | Direct build | spec.rs:44-56 python() builds argv and ProcessSpec with no json!/re-parse | verified |
| 3f8d-f36 | No consumer | The packet's reason is "adds API with no consumer"; I did not search for a JobKind consumer | justified_nonfix |
| 3f8d-f37 | Doc-only ask | The finding asks for documentation and sealing; no record demands it | justified_nonfix |
| 3f8d-f38 | Doc-only ask | The finding asks for documentation only; no record requires dyn Tx | justified_nonfix |
| 3f8d-f39 | Documented limit | error.rs:87-94 documents "five completed attempts"; both adapters call retry (db-sqlite ports/body.rs:130, db-sqlx adapter.rs:57); REQ-STO-0104 only requires the limit be documented | justified_nonfix |
| 3f8d-f40 | Reason unsupported | The cited REQ-INV-0007 says nothing about waiting for output EOF; REQ-INV-0003 says keep draining "until the child exits"; process.rs:49-70 waits for pipe EOF | unresolved |
| 3f8d-f41 | Trait limits it | `Invoker::validate(&self, spec)` (invoker.rs:11) takes no timeout; check stays in execute() at spec.rs:63 with a literal 86400. The triage note said accept while the closure said reject | justified_nonfix |
| 49h5-f1 | ruled, allow added | `crates/sc-cron/src/lib.rs:162` carries a same-line allow citing ADR-RUN-0011 pt 6. Pt 6 is unchanged on develop and still says production follows pts 1-2. Accepted on pyr decision run-faw6.13 | justified_nonfix |
| 49h5-f2 | records merged | develop `docs/architecture.md:3086,3168,3226`: ADR-RUN-0023, ADR-RUN-0025 and ADR-RUN-0026 are Active | verified |
| 49h5-f3 | records merged | develop `docs/architecture.md:132-137,212`: sc-storage, sc-runtime-db-sqlite, sc-invoke and monty-invoke rows and ADR-RUN-0303 are Active | verified |
| 49h5-f4 | records merged | develop `docs/architecture.md:132-137`: sc-cron, sc-invoke and monty-invoke rows are present | verified |
| 49h5-f5 | rejected, ceremony | The remedy asked for a traceability matrix, a process artifact. Per-bead Records exist per the packet | justified_nonfix |
| 49h5-f6 | fixed in code | `crates/sc-cron/src/lib.rs:260-273` returns `LimitReached` from the transaction. `Activity::enter` (502) is infallible and `try_enter` (508) is the exclusive path. No `expect` or `unwrap` in `crates/sc-cron/src/lib.rs` | verified |
| 49h5-f7 | fmt claimed clean | `cargo fmt` cannot be run. `crates/sc-cron/src/result_write_tests.rs:65-73` has multi-statement lines and lines over 100 columns. Whether rustfmt tolerates them is unproven | unresolved |
| 49h5-f8 | fixed in code | `crates/sc-cron/src/lib.rs:455-489` logs the storage error and retries after a minute. Test `crates/sc-cron/src/result_write_tests.rs:98` fails the write and checks the scheduler keeps running | verified |
| 49h5-f9 | covered by amendment | develop `docs/sc-invoke/requirements.md` REQ-INV-0005 (0.2.0) states the relative-argv and PATH wording | justified_nonfix |
| 49h5-f10 | records merged | develop `docs/sc-cron/requirements.md`, REQ-CRON-0101: normal (non-dev) dependency only, dev-dependencies permitted | verified |
| 49h5-f11 | fixed in code | `template/crates/daemon/src/cron.rs:195-210` maps `InvalidSpec` and `UnknownKind` to `CRON.INVALID_JOB`, other kinds to `CRON.JOB_FAILED` | verified |
| 49h5-f12 | split decision | Version part: owner PRD-ENG-4 is "Keep it simple"; `crates/sc-cron/Cargo.toml:18-23` still has `>=` versions. NFR scope and cache parts are rejected. A recorded NFR decision for monty-invoke is unconfirmed | justified_nonfix |
| 49h5-f13 | partly fixed | The Invoke-kind mapping is fixed (`daemon/src/cron.rs:195`). `CronError` (`crates/sc-cron/src/lib.rs:79`) is still Debug-only. Display and Error rejected as new surface | justified_nonfix |
| 49h5-f14 | partly fixed | The CLI sends the path constant, not a verb string (`template/crates/cli/src/lib.rs:312-349`). Typed MCP structs are still absent (`daemon/src/mcp.rs:134`), rejected as added surface | justified_nonfix |
| 49h5-f15 | out of scope | The Phase-h intent (`docs/plans/phase-h/intent.md`) names SQLite and sqlx and has no Postgres or MySQL cron goal. The `Cron<SharedDb>` weld remains. Pyr decision run-faw6.15 | justified_nonfix |
| 49h5-f16 | rejected by record | develop REQ-MINV-0002: "MUST compile a given source text at most once". An LRU or bounded cache was rejected | justified_nonfix |
| 49h5-f17 | fixed in code | `crates/sc-cron/src/lib.rs:379` uses `Error` for failures and `Info` otherwise. The production invoker build is single (`daemon/src/cron.rs:89`) | verified |
| 49h5-f18 | partly fixed | `crates/monty-invoke/src/async/mod.rs:14-18`: `validate` compiles and returns `InvalidSpec`. The run-time kinds are unchanged, with the rejection recorded | verified |
| 49h5-f19 | claimed fixed | Timeout bound at `crates/sc-invoke/src/spec.rs:65`, `crates/monty-invoke/src/engine.rs:31` and `crates/sc-cron/src/lib.rs:235`. 4096 truncation at `sc-invoke/src/lib.rs:66`, `monty-invoke/src/lib.rs:102` and `sc-cron/src/lib.rs:33 | unresolved |
| 49h5-f20 | open, no decision | `template/workspace.template.toml:24-26` still has `version = "0.5.0"` for the three publish=false crates. No closure | unresolved |
| 49h5-f21 | fixed in code | `crates/sc-cron/src/lib.rs:16,419-420` bounds the drain with `DRAIN_GRACE` of 5 s. Test `crates/sc-cron/src/tests.rs:892`. develop REQ-CRON-0111 amended to a bounded grace | verified |
| 49h5-f22 | fixed in code | `crates/monty-invoke/src/async/mod.rs:14-18`: `validate` compiles and returns `InvalidSpec` | verified |
| 49h5-f23 | partly fixed | Same as f14: the CLI body is built from path constants. The typed verb enum was rejected | justified_nonfix |
| 49h5-f24 | partly fixed | The error text reads "row name mismatch" (`crates/sc-cron/src/lib.rs:120`). The id removal was measured at +8 lines and dropped. grep of `docs/sc-cron/*.md` for scan-all rationale found nothing | unresolved |
| 49h5-f25 | partly fixed | Same as f13. Debug strings remain (`crates/sc-cron/src/lib.rs:46,485`). Display and Error rejected | justified_nonfix |
| 49h5-f26 | fixed in code | `template/crates/daemon/src/cron.rs:203-208`: `InvalidSpec` and `UnknownKind` to `InvalidInput`, the rest to `CRON.JOB_FAILED` | verified |
| 49h5-f27 | claimed fixed | Same as f19: the timeout bound is still hand-coded in three crates. The newtype was rejected, so the duplication persists | unresolved |
| 49h5-f28 | rejected | `crates/sc-cron/src/lib.rs:531` keeps the `Timestamp::MAX_UTC` sentinel. The remedy only adds complexity | justified_nonfix |
| 49h5-f29 | partly fixed | Same as f14. The CLI has no verb String. The typed request enum was rejected | justified_nonfix |
| 49h5-f30 | partly fixed | `Activity::try_enter` and `enter` are split and `LimitReached` is returned. `crates/monty-invoke/src/async/mod.rs:10` still runs `JobKind::new("monty").expect(...)` on every `kind()` call | unresolved |
| 49h5-f31 | fixed in code | `crates/monty-invoke/src/async/mod.rs:14-18` returns `InvalidSpec` on compile failure. The run-time kind stays `Panicked`, kept per REQ-INV-0006 | verified |
| 49h5-f32 | fixed in code | `template/crates/store-sqlite/src/lib.rs:124` uses `.map_err(StoreError::from)`. `outcome_kind` still uses `{:?}` (`crates/sc-cron/src/lib.rs:391`); `as_str` rejected | verified |
| 49h5-f33 | rejected | Justification comments only, no defect. `crates/monty-invoke/src/lib.rs:30` and `crates/sc-cron/src/lib.rs:496` still use `std::sync::Mutex` | justified_nonfix |
| 49h5-f34 | rejected | `CronApp` and `Clock` (`crates/sc-cron/src/lib.rs:127,138`) are plain public traits. No capability lost | justified_nonfix |
| 49h5-f35 | fixed in code | `crates/sc-cron/src/lib.rs:417-420` drain is bounded. `crates/monty-invoke/src/engine.rs:137-141` checks cancel only at checkpoints. Test `crates/sc-cron/src/tests.rs:892` covers an ignore-cancel job, not a Monty non-suspending lo | verified |
| 49h5-f36 | fixed in code | Same as f8. Tests `crates/sc-cron/src/tests.rs:615,646` cover storage failure and retry | verified |
| 49h5-f37 | rejected | grep of `docs/sc-cron/requirements.md` and `docs/requirements.md` found no global concurrency requirement | justified_nonfix |
| 49h5-f38 | rejected by record | The cache and compile-errors parts follow REQ-MINV-0002. No max source length or compile-outside-lock was addressed or rejected | unresolved |
| 49h5-f39 | ruling | `crates/sc-cron/src/lib.rs:322` still uses `CancellationToken::new()` for trigger. The packet cites a ruling. Drain bounded per f21 | justified_nonfix |
| 49h5-f40 | partly fixed | `crates/sc-cron/src/lib.rs:485-486` logs the `JoinError`. Emit failures are still dropped (`:410` `let _ = log.emit`). `run_loop` still selects every row (`:457`) | unresolved |
| 49h5-f41 | ruff format claimed | `ruff format` cannot be run. The lines I read at `tests/unit/generation/test_cron_environment.py:90-93` and `test_runtime_ecosystem_upgrade.py:393-418` look formatted | unresolved |
| faw6-f1 | record fix landed | develop arch_dev.md:2711 (ADR-0012 pt1) and :2193 (ADR-0301 pt1) allow store-sqlite on sc-runtime-db-sqlite; frozen tree Cargo.toml:16 depends on it, so code and records match | verified |
| faw6-f2 | rejected, ADRs Active | develop arch_dev.md:3088, :3170, :3228 show ADR-0023/0025/0026 Status Active. An adrs list on wave beads is ceremony | justified_nonfix |
| faw6-f3 | record fix landed | develop ADR-0015 is amended (hook/sqlite subsystems, no `baselines.json`, `check_benchmark_tag.py` as gate). `scripts/check_release_evidence.py` absent in frozen tree | verified |
| faw6-f4 | publish=false dropped | `grep publish` finds none in `crates/sc-cron`, `sc-invoke`, `monty-invoke`, or root Cargo.toml. `template/workspace.template.toml:24-26` names them at 0.5.0, so the two now agree | verified |
| faw6-f5 | declined, Rand ruling | `crates/sc-cron/src/lib.rs:162` allow now reads "Clock adapter waits for its deadline (ADR-RUN-0011 point 6)". Rand-declined wording | justified_nonfix |
| faw6-f6 | rejected, REQ amended | develop req_cron_dev.md:400-410 REQ-CRON-0111 now says bounded 5 s grace, no result for unfinished jobs. `lib.rs:16,420` and test `tests.rs:895-914` match | justified_nonfix |
| faw6-f7 | rejected, REQ amended | develop REQ-CRON-0110 adds the scheduler-failure error event. `lib.rs:359,456,485` (`log_result(None, Some(..))`) matches | justified_nonfix |
| faw6-f8 | rejected stale claims | `lib.rs:235-240` keeps the range check (2509ea3 is an ancestor). `monty-invoke/src/lib.rs:30` caches `Err`, consistent with REQ-MINV-0002 "compile at most once". Caveat: REQ-CRON-0103 does not mention a timeout range | justified_nonfix |
| faw6-f9 | fixed, negative test | `check_benchmark_tag.py:84-97` takes the newest campaign naming the commit. `sqlite/evidence.py:29` fails if `passed` is not True. `tests/unit/ci/test_benchmark_tag.py:229-270` is a failed-rerun negative test | verified |
| faw6-f10 | root recipes removed | `Justfile` has no benchmark recipes. `SKILL.md:29-51` uses `just --justfile scripts/benchmark/justfile` | verified |
| faw6-f11 | rejected as ceremony | Remedy is a requirements list on every bead, a traceability matrix. Beads not visible to me. Rulings cite records | justified_nonfix |
| faw6-f12 | partly fixed | ADR-0015 amended on develop. But `site/index.html:19` links only `benchmark-monty`; `site/reports/benchmark-hook` and `benchmark-sqlite` exist unlinked | unresolved |
| faw6-f13 | record row added | aba1722 adds an `ops.rs`/`ports/` row to `docs/sc-runtime-db-sqlite/architecture.md`. `ops.rs:60` shows the inline check. It is on develop only | verified |
| faw6-f14 | declined, Rand ruling | `template/README.md:5-6` still says "any component table statements". `store-sqlite/src/lib.rs:23` `apply_schema` takes only `WIDGETS_SCHEMA`. Stale, but Rand-declined as wording | justified_nonfix |
| faw6-f15 | declined, claim holds | `crates/sc-runtime-db-sqlx/Cargo.toml:15-16` enables `mysql-rsa` and `tls-rustls-ring-webpki`. No record found requiring a cargo-tree assertion | justified_nonfix |
| faw6-f16 | rejected, ruling holds | `template/crates/daemon/src/cron.rs:204-207` maps InvalidSpec/UnknownKind to INVALID_JOB/InvalidInput, other kinds to JOB_FAILED/Internal | justified_nonfix |
| faw6-f17 | rejected, doc says can | `template/crates/schema/src/lib.rs:626` says driver setup "can return Connection" and the classification is preserved. Matches the ruling | justified_nonfix |
| faw6-f18 | partly fixed | `lib.rs:337-340` truncates `last_error` to 4096. But `lib.rs:359` logs the untruncated `result`; `log_result` emits `error` and `output` unbounded (`lib.rs:395-404`) | unresolved |
| faw6-f19 | rejected, ruling holds | `template/crates/daemon/src/mcp.rs:45` public `service(stores)`, `:20` `runtime_service`. Kept deliberately per run-faw6.7 ruling | justified_nonfix |
| faw6-f20 | rejected, consumer code | `daemon/src/cron.rs:79,125,228` use `Cron<SharedDb>`. It is template example code, and no record requires generic storage | justified_nonfix |
| faw6-f21 | fixed | `boundaries/sc-cron/sc-cron.toml:21` lists `tokio` in `allowed_dev_dependencies`. `boundaries/sc-invoke/sc-invoke.toml:20` lists `tokio` under `allowed_dependencies` (it covers the dev edge) | verified |
| faw6-f22 | duplicate of f6 | f6 is accounted for. REQ-CRON-0111 amended (develop req_cron_dev.md:400) | justified_nonfix |
| faw6-f23 | partly fixed | Wrapper is deleted and the clean-tree check is at `check_benchmark_tag.py:110-122`. But `docs/development/sc-publish.md:137,144` still name `site/reports/benchmark-monty/` | unresolved |
| faw6-f24 | rejected as ceremony | No incident cited. I did not find a rule scanning `scripts/benchmark/**/Cargo.toml`, and the ruling says one has no observed defect | justified_nonfix |
| faw6-f25 | rejected | Copies are in the harness, README and tests. `template/crates/daemon/src/cron.rs:17` is consumer-owned application DDL, the "application owns the DDL" option in f25's own remedy. Caveat: "0 production lines" is loose | justified_nonfix |
| faw6-f26 | duplicate of f17 | f17 is accounted for | justified_nonfix |
| faw6-f27 | duplicate of f19 | f19 is accounted for; `mcp.rs:60,99` match | justified_nonfix |
| faw6-f28 | duplicate of f17 | f17 is accounted for | justified_nonfix |
| faw6-f29 | rejected, run-faw6.9 ruling | `lib.rs:456,485` log `format!("{e:?}")`. Ruling cited, bead text not visible | justified_nonfix |
| faw6-f30 | rejected, run-faw6.9 ruling | `lib.rs:363-367` still takes two `Option`s. Ruling cited | justified_nonfix |
| faw6-f31 | rejected, lock is sync | `monty-invoke/src/lib.rs:70-90` guard is held only across synchronous compile, no `.await`. Caveat: the cited "ADR-0011 point 4" is actually point 2 | justified_nonfix |
| faw6-f32 | rejected, comment only | `lib.rs:496` `type Active` still has no comment. Pure comment request | justified_nonfix |
| faw6-f33 | rejected, follows f19 | `mcp.rs:99` keeps the CRON.DISABLED arm as the typed refusal for a service built without cron | justified_nonfix |
| faw6-f34 | rejected, consumer code | `daemon/src/cron.rs` is template code. Ruling cited | justified_nonfix |
| faw6-f35 | fixed | `lib.rs:455-482` logs a storage error and retries within a minute instead of returning Err. `composition.rs:46-76` still surfaces a worker failure at cleanup | verified |
| faw6-f36 | rejected, bounded | `lib.rs:322` `trigger` uses a fresh token. `add()` caps timeout at 24 h (`lib.rs:235-240`). No record requires shutdown to cancel triggers | justified_nonfix |
| faw6-f37 | rejected, cap exists | `daemon/src/cron.rs:30` `max_schedule_rows: Some(10)` and `:109-110` `with_max_schedules`. `config/default.json:20` sets 10 | justified_nonfix |
| faw6-f38 | rejected, Off is explicit | develop REQ-CRON-0110 says "At `LogLevel::Off`, MUST emit no events". `lib.rs:372` matches | justified_nonfix |
| faw6-f39 | declined, Rand ruling | `lib.rs:417` still says the job "keeps running". `tests.rs:910-913` shows it is aborted and unreported. The comment is false, but Rand declined it as wording | justified_nonfix |
| faw6-f40 | ceremony | Owner's version-floors policy (run-faw6.34) is cited. I found no repo record for it. `docs/requirements.md:4289` argues for pinning only `rmcp` | justified_nonfix |
| faw6-f41 | fixed | 0a26eb9 is an ancestor and reformats `template/scripts/consumer_checks.py:39-42` and `test_line_budgets.py`. I could not run ruff | verified |
| phase-h.11-f1 | covered by #316 | docs/architecture.md:2723 still names check_release_evidence.py; scripts/check_benchmark_tag.py exists; #316 aa07b3c not in tree; accepted per brief | justified_nonfix |
| phase-h.11-f2 | declined, Rand rule | architecture.md ADR-RUN-0022 at :2979 still Proposed in tree; Rand 07:45 ruling and #316 named | justified_nonfix |
| phase-h.11-f3 | declined, Rand rule | Sprint-doc requirements list judged a process artifact; Rand 07:45 ruling named in packet | justified_nonfix |
| phase-h.11-f4 | rejected, not defect | body.rs:96,196 insert_row callers use insert_sql (ports/mod.rs:115 row.values()); sc-storage lib.rs:39 validates every value; NaN Real fails | justified_nonfix |
| phase-h.11-f5 | covered by #316 | requirements.md:397 REQ-CRON-0111 still says "wait for each"; amendment f38e16f only via #316; accepted per brief | justified_nonfix |
| phase-h.11-f6 | covered by #316 | requirements.md:353 REQ-CRON-0110 has no storage-failure text in tree; aa07b3c via #316; accepted per brief | justified_nonfix |
| phase-h.11-f7 | declined, Rand rule | Evidence inventory is a process artifact; Rand 07:45 ruling named | justified_nonfix |
| phase-h.11-f8 | declined, Rand rule | lib.rs:418 comment still says the job "keeps running"; wording-only, ruling named; comment is wrong against JoinSet drop | justified_nonfix |
| phase-h.11-f9 | declined, Rand rule | Test tidiness; the publish.py:55 summary guard exists; Rand 07:45 ruling named | justified_nonfix |
| phase-h.11-f10 | declined, Rand rule | Test coverage item; Rand 07:45 ruling named | justified_nonfix |
| phase-h.11-f11 | declined, Rand rule | template/crates/daemon/Cargo.toml:42 has ">=3.9"; PRD-ENG-5/6 found in docs/prd; PRD-ENG-4 not checked; ruling named | justified_nonfix |
| phase-h.11-f12 | declined, Rand rule | docs/plans/phase-b/sprint-b-7-store-adaptor.md:83 documents copy_shared_rows; ruling named | justified_nonfix |
| phase-h.11-f13 | declined, Rand rule | Log formatting style; Rand 07:45 ruling named | justified_nonfix |
| phase-h.11-f14 | declined, Rand rule | LogLevel not non_exhaustive; the rule rejects it as an API addition; ruling named | justified_nonfix |
| phase-h.11-f15 | declined, Rand rule | lib.rs:372 Off suppresses events, :482 retries 1 minute; claim holds; ruling named | justified_nonfix |
| phase-h.11-f16 | covered by #316 | Drain bound and scheduler failure covered by #316 (f38e16f, aa07b3c); accepted per brief | justified_nonfix |
| phase-h.11-f17 | declined, Rand rule | The 4096-byte bound remains hand-written in three crates; a shared helper needs a new public item; ruling named | justified_nonfix |
| phase-h.11-f18 | partial fix | evidence.py:116-120 render() is status-aware and escapes the error. publish.py:31 still does payload["commits"]["sc-runtime"] before the FAIL path, so a missing commits key raises KeyError | unresolved |
| phase-h.11-f19 | declined, Rand rule | membership.rs:9 CopyRollup is still pub; the sprint-b-7 record documents the helper; ruling named | justified_nonfix |
| phase-h.11-f20 | declined, Rand rule | Log formatting style; Rand 07:45 ruling named | justified_nonfix |
| phase-h.11-f21 | declined, Rand rule | lib.rs:418 comment unchanged; README post-grace behaviour not stated; wording-only, ruling named | justified_nonfix |
| phase-h.11-f22 | declined, Rand rule | lib.rs:372 and :458-482 show Off silences events while the scheduler retries; claim holds | justified_nonfix |
| phase-h.11-f23 | declined, Rand rule | Log text size; no record requires a bound; ruling named | justified_nonfix |
| phase-h.11-f24 | declined, Rand rule | daemon Cargo.toml:42 ">=3.9"; same floors-only policy as f11 | justified_nonfix |
| phase-h.11-f25 | rejected, fmt clean | `rustfmt --check --edition 2024 crates/sc-cron/src/tests.rs` returned rc=0 at frozen HEAD; line 635 is 99 columns | justified_nonfix |
| phase-h.11-f26 | declined, Rand rule | Test coverage item; Rand 07:45 ruling named | justified_nonfix |
| phase-h.11-f27 | declined, Rand rule | Test coverage item; Rand 07:45 ruling named | justified_nonfix |
| phase-h.11-f28 | declined, Rand rule | Test coverage item; Rand 07:45 ruling named | justified_nonfix |
| phase-h.11-f29 | declined, Rand rule | daemon Cargo.toml:42 ">=3.9"; same floors-only policy as f11 | justified_nonfix |
| phase-h.11-f30 | partial fix | hook/campaign.py:21-22 still has two adjacent `from source_state import` lines. ruff.toml is format-only, and 14a09ff is an ancestor | unresolved |
| phase-h.11-f31 | declined, Rand rule | Test tidiness; Rand 07:45 ruling named | justified_nonfix |
| phase-h.11-f32 | covered by #316 | architecture.md:2723 still stale in tree; check_release_evidence.py is deleted; fix is in #316 aa07b3c; accepted per brief | justified_nonfix |
| 49h5.2 | thread removed | process.rs reap_status is `tokio::time::timeout(5s, wait)`; no thread, mpsc or spawn-failure arm. | verified |
| 49h5.3 | single path binding | spec.rs:36-45 `let first = Path::new(...)`, then is_empty and is_relative checks. | verified |
| 49h5.4 | README counts gone | crates/sc-invoke/README.md has no per-file breakdown or test counts, and no scratch/sc-invoke reference; it points to sc-lint. | verified |
| 49h5.5 | rejected, rationale holds | sc-cron/src/lib.rs:235 check kept; REQ-CRON-0103 rationale (docs/sc-cron/requirements.md:149) says unrunnable schedules are refused at add; test tests.rs:823 covers it. | justified_nonfix |
| 49h5.6 | expects removed | sc-cron lib.rs has no expect(); lib.rs:502-516 splits enter (infallible) and try_enter (Option). | verified |
| 49h5.7 | truncation dropped | sc-cron lib.rs:168-173 invoke_error builds InvokeError directly with no truncation loop. | verified |
| 49h5.8 | checked, no change | sc-cron lib.rs:185-198 manual Clone still present; the "+4 to keep the public shape" claim is plausible and I did not measure it. | justified_nonfix |
| 49h5.9 | no sort in loop | sc-cron lib.rs:457 run_loop calls storage.select(&Query::new(Filter::all())) directly; the sort stays in list() at :279. | verified |
| 3f8d.17 | stale reject, defect gone | crates/sc-invoke/src/process.rs:15-200 has no ReapTimer or thread (git grep empty); reap_status uses tokio::time::timeout and a start_paused test. Reject reason is stale; outcome met via run-49h5.2. | justified_nonfix |
| 3f8d.18 | kept PATH search | spec.rs:137-166 resolve_program kept; relative branch moved to validate (spec.rs:40-45). tests/contract.rs:519-550 PATH test exists; 6c14d4c is an ancestor. REQ-INV-0005 still has no PATH text. | justified_nonfix |
| 3f8d.19 | outcome enum applied | process.rs:27 `outcome: Result<ExitStatus,(ErrorKind,String)>`; spec.rs:98-100 maps it with no expect. | verified |
| 3f8d.20 | macro dedupes invokers | invoker.rs:41-65 spec_invoker! macro generates both impls; public structs kept. | verified |
| 3f8d.21 | round trip removed | spec.rs:36-38 `ProcessSpec::deserialize(spec)` with no clone; python() builds a ProcessSpec and calls validate (spec.rs:50-63). | verified |
| 3f8d.22 | std helper used | lib.rs:66 `message.truncate(message.floor_char_boundary(4096))`. | verified |
| 3f8d.23 | features trimmed | sc-invoke/Cargo.toml: prod tokio is macros/process/io-util/sync/time, tokio-util has no features; rt-multi-thread and net are dev-only. | verified |
| 3f8d.24 | fixture renamed | tests/unit/test_production_tool_boundary.py:387 uses "hook-consumer v0.1.1\nmonty v1.6.0", not sc-invoke. | verified |
| 3f8d.25 | trigger kept, condition recorded | scratch/** present in the 5 workflows (line 14). `bd show run-phase-h` line 18 records the deletion condition. | justified_nonfix |
| 3f8d.26 | TLS feature added | sc-runtime-db-sqlx/Cargo.toml:13 postgres = [sqlx/postgres, sqlx/tls-rustls-ring-webpki]; no tls or mysql-rsa lines in the template store-postgres or store-mysql Cargo.toml. | verified |
| 3f8d.27 | NULL keys refused | sc-storage/src/query.rs:59 refuses Null key parts; sqlite src has no `IS ?`, nullable_key or null-delete branch; ports/mod.rs:18-25 uses predicate(). | verified |
| 3f8d.28 | PoolClosed to Closed | sqlx common.rs:19 `PoolClosed => K::Closed`; retryable = conflict // unavailable, and PoolClosed is in neither; unit test at :52-57. | verified |
| 3f8d.29 | partial applied | sqlite writer/ops.rs:203 and :235 use crate::constants::CODE_SQLITE; the bare literal is only in constants.rs:2. The two new constants were rejected by triage. | verified |
| 3f8d.30 | redact copy deleted | grep "redact" over crates/sc-runtime-db-sqlx has no hits; common.rs has no redact fn or test. | verified |
| 3f8d.31 | prepare_cached applied | sqlite batch.rs:14 and writer/ops.rs:147 use prepare_cached. | verified |
| 3f8d.32 | key columns unwrapped | sqlx mysql.rs:23-24 text_columns filters out T::KEY_COLUMNS, so BINARY is not applied to keys. | verified |
| 3f8d.33 | clones removed | sqlx adapter.rs:120 and :123 `b.push_bind(s)` with no clone. | verified |
| 3f8d.34 | key SQL deduped | ports/mod.rs:18 select_by_key_sql uses RowType::predicate; body.rs:67 and :163 both call it. | verified |
| 3f8d.35 | wrappers removed | sqlite src has no `fn invalid`; the only `use crate::error::closed` is transaction/bridge.rs:5; the transaction.rs re-export is gone. | verified |
| 3f8d.36 | declined, rows remain | sc-lint.toml:139-142 still lists the 4 missing sc-storage paths (src/async/, src/sync/ exist instead). Commit 1173933 exists; the Rand rule is cited in the close reason. | justified_nonfix |
| 3f8d.37 | store-sqlite uses schema | template/crates/store-sqlite/src/lib.rs:64-89 uses WidgetRow and StoreError::from; no WidgetData or map_error; schema has no redundant arm (lib.rs:286 `_ => Query`). | verified |
| 3f8d.38 | partial by ruling | store-sqlite part done. store-postgres:68,82 and store-mysql:77,91 still carry their own read_rows/write_rows; arch-ai ruling 01M9815X is named. | justified_nonfix |
| 49h5.10 | fixed verified | crates/sc-cron/Cargo.toml tokio features are ["macros","rt","sync","time"]; rt-multi-thread is gone | verified |
| 49h5.11 | fixed verified | crates/sc-cron/src/lib.rs has no `#[path]`, `mod implementation` or `use super`; the async/ directory is absent | verified |
| 49h5.12 | fixed verified | crates/monty-invoke/README.md: grep for Git-pinned, scratch, 414, 331 and 700 finds nothing; file ends at the design notes | verified |
| 49h5.13 | rejected adds-surface | sc-invoke/src/lib.rs:64 `InvokeError::new` is still pub(crate); monty-invoke lib.rs:100 error() is unchanged; intent.md:54 forbids net public items | justified_nonfix |
| 49h5.14 | rejected adds-surface | The timeout literals remain in monty-invoke engine.rs:~31 and sc-invoke spec.rs:65; a shared checker would add a public item (intent.md:54) | justified_nonfix |
| 49h5.15 | fixed verified | monty-invoke/src/engine.rs run(): no job.kind check remains; it opens with the timeout check | verified |
| 49h5.16 | fixed verified | monty-invoke/Cargo.toml: tokio ["rt"], tokio-util has no features, tokio macros sit under [dev-dependencies] | verified |
| 49h5.17 | dropped by-ruling | monty-invoke lib.rs:31,41,77 keep the compile counter. REQ-MINV-0002 says "at most once"; cache.len() cannot detect a second compile of the same key. The ruling id is not named, but the reason holds. | justified_nonfix |
| 49h5.18 | fixed verified | engine.rs drive(): the Complete arm sits in the single match and there is no unreachable!(). host() still looks up the handler once, which is acceptable. | verified |
| 49h5.19 | rejected adds-surface | async/mod.rs:10 still has the fixed "monty" kind; the fix adds configurable-kind surface, and intent.md:54 plus REQ-MINV-0001 back the rejection | justified_nonfix |
| 49h5.20 | rejected adds-surface | monty-invoke lib.rs:~81 still has the literal "hook.py"; making it configurable adds surface (intent.md:54) | justified_nonfix |
| 49h5.21 | fixed verified | docs/sc-runtime-db-sqlite/architecture.md:112 now reads "restored at f0faaa6 and stay exported"; lib.rs still exports the types | verified |
| 49h5.22 | fixed verified | sc-runtime-db-sqlx/src/common.rs: PoolTimedOut maps to K::Timeout; tests/pool_deadline.rs:66,96 assert Timeout | verified |
| 49h5.23 | covered by-records | Cited PR #316 (573b579) is not an ancestor of the frozen commit, and grep of docs/sc-runtime-db-sqlx for TLS/rustls/sslmode finds nothing. The brief accepts #316 as authorization. | justified_nonfix |
| 49h5.24 | fixed verified | sc-runtime-db-sqlite/src/ports/mod.rs:114 insert_sql has no `Insert` alias and no repeated key_values check | verified |
| 49h5.25 | fixed verified | writer/ops.rs: grep for `stored(` and `fn written` finds nothing; the changed-count check is inline near line 204 | verified |
| 49h5.26 | fixed verified | postgres.rs:21 text_columns now filters KEY_COLUMNS, same as mysql.rs:24. The information_schema cache was rejected at triage as net-positive lines (intent.md:54). | verified |
| 49h5.27 | covered keep-ruling | `bd show run-faw6.8`: Rand ruling via apyr 01M98R821AY72KK69W59D1FTV9 keeps the API. Both reader-metrics types are still exported and requirements.md:43 still mandates them. | justified_nonfix |
| 49h5.28 | fixed code+records | Code side: template has no sqlx.toml and no db-prepare recipe in Justfile or scripts. Records side: docs/requirements.md:2034,2097-98 and architecture.md:847+ still name db-prepare, and #316 (aa238a6) is not an ancestor of the fro | verified |
| phase-h.9.28 | open follow-up | bead open; hexide-bd formula cannot pour an empty fix-only wave; arch-ai acceptance as upstream follow-up recorded; no fix or deferral authorization beyond that | unresolved |
| 49h5.29 | fixed verified | template/crates/daemon/src/mcp.rs:44 `service(stores: Stores)` has one shape; the cron cfg moved inside the WidgetServer::new call; widget_mcp.rs:24 binds it | verified |
| 49h5.30 | fixed verified | store-mysql/src/lib.rs:12-15 now says the features "support caching_sha2_password" without claiming the crate enables them; lines 127 and 255 say "sqlx is built with", which is true via sc-runtime-db-sqlx | verified |
| 49h5.31 | fixed verified | template/crates/store-sqlite/src/lib.rs:23 `apply_schema(database: &SharedDb)` has no component_tables parameter | verified |
| 49h5.32 | fixed verified | template/crates/daemon/src/cron.rs: only `invoke` exists (line 124); no `execute` wrapper | verified |
| 49h5.33 | fixed verified | cli/src/lib.rs:328-355 maps each CronAction to a CRON_*_PATH constant directly; grep for "unknown cron" finds nothing | verified |
| 49h5.34 | fixed verified | template/scripts/consumer_checks.py:13,40,77 use tomllib.loads | verified |
| 49h5.35 | fixed verified | grep for patch_crate_names over scripts/ and tests/ finds nothing | verified |
| 49h5.36 | fixed verified | grep for "cargo tree" in template/crates/store-mysql/src/lib.rs finds nothing | verified |
| 49h5.37 | fixed verified | grep for cron_commands over tests/unit, template and wizard finds nothing. The refused fixture tests/fixtures/refused/cron-commands-without-cron.json remains; it is a refusal-case fixture, not one of the cited uses. | verified |
## Notes

- **JEV was not run.** The reference says to use JEV to screen clear fixed-code checks. The recorded Jev authorization (`.sc/plan-anchor/authorization.md`) covers Phase C plan and development reviews, not post-mortem payloads, and I did not ask for a new decision. Every finding was instead verified by a read-only reader against source. `post_mortem_jev.status` is set to `not_applicable` only because the completion script accepts nothing else besides `completed`; it was NOT run.
- **Frozen commit:** `git rev-parse HEAD` in `/Users/randlee/github/sc-runtime-worktrees/review/phase-h-final` equals `b873f4d603437493ed06e938bf9af2c49a9f67b4`. The `.5` conservative integration review closed at this SHA with zero findings (apyr 01M99219VHGBDK1BWNWCGAJF05, per pyr).
- **Not the final SHA.** apyr says the final floor-only change `.12` is still being built. Findings verified here need a scoped delta check at the final integrated SHA (apyr: no restart). The wave-5 verifier also notes `rmcp >=3.9` is the intended floor policy.
- **Unresolved is not the same as broken.** Several unresolved rows are a verifier asking for a recorded decline or a formatting receipt (49h5 f7/f41, qg3t f8, faw6 f12). wave-5 f18 and f30 were reported as independently accepted by runs at 14a09ff (apyr 01M98Z3V57V0PA1HW6TPRMXNNM); the reader found `publish.py:31` still raises KeyError on a missing `commits` key and the two adjacent `source_state` imports unmerged at b873f4d. I list them as unresolved and leave the routing to the task assigner. wave-5 f4 (NaN insert) was my own error; StorageRow::values() validates (sc-storage lib.rs:39), triage rejection stands.
- **Not independently checked:** rulings and bead text outside the packets (run-faw6.7/.9/.11/.34, run-lgn5, ruling 01M9815X, "Rand 07:45 rule"), the #316 diffs themselves, line counts, and any test, clippy, fmt or ruff result. No builds or tests were run by me or the readers. H1-H7 done-when evidence is in the earlier comments on run-phase-h.6.
- **Lines removable per crate:** none estimated; this is a conservative post-mortem with no new review sweep (apyr).


- Deltas recorded, not re-reviewed whole-phase: 25da244 (closeout docs, records merge-forward, sc-cron SQLite tests moved to sc-cron-sqlite-tests, SQLite floors 140_000/24_000) read by run-qa read-only; 2d67038 (one deterministic test-only fix in template/crates/store-sqlite/src/lib.rs, branch fix/phase-h-deterministic-sqlite-test) accepted per apyr/pyr, not read by run-qa. Reconciliation verdict is pinned at b873f4d. Final CI green is NOT claimed; run-phase-h.16 (stale boundary/publish-contract checks exposed by hosted CI) remains open with runl. scripts/benchmark edit differs from tag benchmark-v0.5.0 (owner decision).
- Deltas recorded, not re-reviewed whole-phase: 25da244 (closeout docs, records merge-forward, sc-cron SQLite tests moved to sc-cron-sqlite-tests, SQLite floors 140_000/24_000) read by run-qa read-only; 2d67038 (one deterministic test-only fix in template/crates/store-sqlite/src/lib.rs, branch fix/phase-h-deterministic-sqlite-test) accepted per apyr/pyr, not read by run-qa. Reconciliation verdict is pinned at b873f4d. Final CI green is NOT claimed; run-phase-h.16 (stale boundary/publish-contract checks exposed by hosted CI) remains open with runl. scripts/benchmark edit differs from tag benchmark-v0.5.0 (owner decision).

## Architect dispositions of the 29 carried findings (pyr)

The report above is unchanged. Each carried finding was later disposed as follows (also in each bead's notes). Hosted CI limits are in the [decision log](decision-log.md#closeout).

| Finding | Disposition |
| --- | --- |
| run-qg3t.wave_end-quality_wave_review-f12 | covered: stale sc-lint.toml exclusions fixed by PR #315 (af3a26d) on develop; arrives with the develop merge-forward onto integrate/phase-h before final check |
| run-qg3t.wave_end-quality_wave_review-f32 | covered: same as f12 (PR #315 via develop merge-forward) |
| run-qg3t.wave_end-quality_wave_review-f28 | declined (remaining half): sqlx-crate tree gate / forbidden_edges is a new gate with no observed defect; boundary allow-lists already gate direct deps (Rand 07:45 rule). Transitive-dep checking recommended to sc-lint upstream |
| run-qg3t.wave_end-quality_wave_review-f30 | declined (remaining half): budget script sqlite special case is tidiness; the gate works (Rand 07:45) |
| run-qg3t.wave_end-quality_wave_review-f8 | declined: requirements list on the wave bead is a traceability artifact (concern_valid_remedy_ceremony; Rand 07:45) |
| run-qg3t.wave_end-quality_wave_review-f9 | declined (remaining half): tests delivered; cargo-tree gate is a new process gate with no defect (Rand 07:45) |
| run-qg3t.wave_end-quality_wave_review-f38 | declined (remaining half): kind/retryable classification is delivered; one code and no with_source loses only text detail, no record requires source chaining (Rand 07:45) |
| run-qg3t.wave_end-quality_wave_review-f39 | declined (remaining half): Closed/Timeout mapping delivered; a contract table is a document artifact; SchemaMismatch is sqlite-only by design (Rand 07:45) |
| run-qg3t.wave_end-quality_wave_review-f55 | declined (remaining half): closure error returned (the fix); rollback failure after a failed closure does not change the outcome; adding tracing is a new dependency no record requires (Rand 07:45) |
| run-3f8d.wave_end-quality_wave_review-f11 | record fix: add 'MySQL 8.0 or later' minimum beside REQ-STO-0103 MySQL collation amendment (Rand 11:17 rule: fix record, continue) -> run-phase-h.14 |
| run-3f8d.wave_end-quality_wave_review-f24 | declined (remaining half): SQLSTATE 40001 conflict mapping delivered; MySQL 1205 lock-wait is a timeout, not a serialization conflict, and no record requires classing it retryable (Rand 07:45) |
| run-3f8d.wave_end-quality_wave_review-f28 | declined (remaining half): per-call JobKind::new(..).unwrap() on a literal is tidiness; const names would add public items (intent.md:54) (Rand 07:45) |
| run-3f8d.wave_end-quality_wave_review-f33 | declined (remaining half): same as 3f8d-f28 |
| run-3f8d.wave_end-quality_wave_review-f40 | declined: draining to pipe EOF is bounded by the job timeout and keeps output complete; REQ-INV-0003 'until the child exits' is satisfied (no output lost, no unbounded wait) (Rand 07:45) |
| run-49h5.wave_end-quality_wave_review-f19 | declined (remaining half): duplicated bounds are the recorded owner decision (no new public item, intent.md:54) |
| run-49h5.wave_end-quality_wave_review-f27 | declined (remaining half): same as 49h5-f19 |
| run-49h5.wave_end-quality_wave_review-f20 | resolved: sc-invoke/monty-invoke/sc-cron are publishable (run-phase-h.11.2, eec0549); template version 0.5.0 is correct; publication itself owner-only |
| run-49h5.wave_end-quality_wave_review-f24 | declined (remaining half): id removal measured +8 lines and dropped (net-positive); scan-all rationale is documentation only (Rand 07:45) |
| run-49h5.wave_end-quality_wave_review-f30 | declined (remaining half): same as 3f8d-f28 |
| run-49h5.wave_end-quality_wave_review-f38 | declined (remaining half): REQ-MINV-0002 cache/compile-errors delivered; max source length / compile-outside-lock not required by any record (Rand 07:45) |
| run-49h5.wave_end-quality_wave_review-f40 | declined (remaining half): JoinError logged (the fix); a failing log sink cannot be logged to; select-all of schedules is bounded by max_schedules (Rand 07:45) |
| run-49h5.wave_end-quality_wave_review-f41 | verified: ruff format --check at b873f4d: 460 files already formatted (pyr) |
| run-49h5.wave_end-quality_wave_review-f7 | verified: cargo fmt --all --check at b873f4d rc=0 (pyr) |
| run-faw6.wave_end-quality_wave_review-f12 | fix: site/index.html links only benchmark-monty; add benchmark-hook and benchmark-sqlite report links -> run-phase-h.14 |
| run-faw6.wave_end-quality_wave_review-f18 | declined (remaining half): stored last_error bounded (the fix); log sink output is the operator's sink, no record bounds it (Rand 07:45) |
| run-faw6.wave_end-quality_wave_review-f23 | fix: docs/development/sc-publish.md:137,144 still name site/reports/benchmark-monty/ -> run-phase-h.14 |
| run-phase-h.11.wave_end-quality_wave_review-f18 | verified for accepted scope: .11.1 scope was the FAIL render (render() status-aware, escaped). publish.py missing-commits KeyError is malformed-input on an internal tool that still fails loudly; declined, no scope growth (Rand 07:45) |
| run-phase-h.11.wave_end-quality_wave_review-f30 | verified for accepted scope: ruff-format failure fixed (14a09ff); two adjacent imports are not a format violation under the format-only ruff config; declined as tidiness |
| run-phase-h.9.28 | out of phase scope: hexide-bd tooling, recorded as upstream follow-up by arch-ai; not a phase-h defect |
