# sc-runtime 0.5.0 plan (draft 3)

Author: pyr, as hexide architect for 0.5.0 planning. For arch-ai and Rand. 3 Dec 2026.
Status: Rand accepted the section 7 recommendations (relayed by arch-ai, 3 Dec 16:00) and pyr leads phase-g until 0.4.0 publishes. Wave 0 (records) and wave 1 (code, 3.7) are dispatched; wave 2 is not. Beads were poured and edited on Rand's instruction (3.4, 3.5).

Sources I hold the plan to: the Hexide pattern, defaults and plan checks (hexide repo), with hexide-lite used only for the wave mechanics (Rand, 3 Dec). Facts were read at these commits: integrate/phase-g 4a45c0a, develop 37a4c0b, PR #249 head 8f5c96b, integrate/phase-d 3f0e25b. Record statuses were read in the stack (#243 head 0e9cfac), which is where they differ from develop. While I wrote this, #249 merged (20:45Z) and phase-g moved to c4d15d0; that commit is 4a45c0a plus #249 and nothing else, so the #249 facts below now describe phase-g.

## Summary

- **The main job of 0.5.0 is the atm SQLite writer** (Rand, 3 Dec): land the adapter, prove parity with atm-core on the benchmark gate, then pin the hot paths at once so the proven code stays low-churn. Everything else is ordered around that chain.
- **That chain is longer than draft 1 said.** arch-ai ruled the order transaction handle → benchmark gate → pins (3 Dec 14:15), so the gate measures the writer that ships. The adapter work is wave 1; the gate and the pins are wave 2, after wave 1's review (3.5). It doesn't wait for sc-cron or for the size work.
- **Three things block a clean start**, all in section 7: the storage records are on develop but the code is on phase-g; the corrected sitr pointers exist only in #243 (develop's still name files and a type that #249 doesn't have); and the approved cron design (v4, 2 Dec) conflicts with the cron storage record in #243.
- **The bead graph is poured as briefs; wave 0 is dispatched** (3.5, 7.0): 9 module beads, 52 work beads in 3 waves (0 to 2), no open decision (Rand closed dec.14 and dec.28 on 3 Dec 16:12). A wave is one review cycle (Rand, 3 Dec 15:03): dependent beads sit in the same wave and parallel work happens inside it. The longest chain is 12 beads and ends in the sc-cron pins. Wave 0: rec.1, rec.7, rec.8 and w0.1 are closed; rec.5 is merged but open and rec.9 closed on its own change (7.4); rec.2 is in work; rec.6 waits on run-gh3i; rec.4 is held (3.6). Two review rounds ran; the fixes from the second were not reviewed again.
- **phase-d's storage design survived**: every storage anchor is carried by a record that is Proposed on develop and, with six exceptions, Active in #243. Retire the branch and close #135 (section 2).
- **I can't show the size target is reachable.** sc-lint counts 17,321 production lines at the phase-g head against 16,203 on phase-f; the SQLite adapter is the whole +1,118. The removals I can name are about 1,360 lines of SQLite code in sc-cron, and the sqlx adapters add 420 to 680 (section 1).
- **Two exit criteria have no measure yet:** cron dispatch latency and monty hook time have no NFR and no number.

## 1. Scope and exit criteria

| # | Criterion | Measured by | State today |
|---|---|---|---|
| E1 | SQLite writer at atm-core parity | NFR-DBSQ-0001 (write) and NFR-DBSQ-0002 (read): `benchmark-gate storage` exits 0 on the controlled host against atm-core 08db61f4; report committed under `site/reports/benchmark-storage/` | Both NFRs are Proposed on develop and Active in #243. `scripts/benchmark/storage/` doesn't exist. The adapter merged in #249 (c4d15d0). |
| E2 | Hot paths pinned | Each hot function has an NFR with a benchmark gate, a sitr pointer and a `HOT PATH <NFR-ID>` marker; `raptor implements validate` clean (ADR-HXB-0002, a hexide-bd record; this repository has no marker record yet, bead run-7y72.rec.4) | No marker exists. Nine sitr pointer files exist. On develop, the SQLite ones name files and a type that #249 doesn't have; #243 (commit 33e9e06) re-points them to the merged code. A planner read all eight corrected queries against phase-g; nobody has run them. |
| E3 | sc-cron on sc-storage | sc-cron depends on `sc-storage` and on no SQLite crate; `ScheduleStore` and `sc-cron/src/sqlite*.rs` are gone; the cron conformance and e2e tests pass | sc-cron has its own SQLite code (production lines by sc-lint: `sqlite.rs` 865, `sqlite_scope.rs` 292, `sqlite_schema.rs` 138, `store.rs` 68). The approved design says something different (Q3). |
| E4 | Size target: 10% fewer production lines expected, 20% stretch | sc-lint production line count against the wave-0 baseline | Measured 3 Dec (table below): 16,203 on phase-f e6ecbc3, 17,321 on phase-g c4d15d0. From 16,203, 10% is 14,583 and 20% is 12,962. Which commit and crates are the baseline is Q5. Two older figures are on file: 15,856 (case-study plan) and 16,753 (run-lead, at 2f055ec). |
| E5 | Records Raptor-clean and judge-jev-passing | Raptor extract with 0 issues; each record passes 3 Jev runs | Step 3 is stopped. 7 of the 28 records in sc-command, sc-config and sc-config-py pass. Nine untouched. A calibration question is with arch-ai (Q6). |
| E6 | Countermetrics hold | Cron tick and dispatch latency; monty hook time against the Python-subprocess baseline; integration tests green; public API removals listed with a ruling | No NFR, benchmark or baseline number exists for cron dispatch. The monty campaign packages `sc_compose_bench` output; I didn't check whether it measures the hook on cron. |

Production lines by crate, from `python -m sc_lint.lint_line_counts --json` (column `prod`). The helper is sc-lint 0.8.5 from the sc-lint checkout, because the repository's own sc-lint environment isn't installed on this machine; the repository's floor is 0.8.9, so the collector should confirm these.

| Crate | phase-f e6ecbc3 | phase-g c4d15d0 | Change |
|---|---|---|---|
| sc-command | 795 | 795 | 0 |
| sc-config | 1,618 | 1,618 | 0 |
| sc-config-py | 160 | 160 | 0 |
| sc-cron | 9,627 | 9,627 | 0 |
| sc-cron-commands | 734 | 734 | 0 |
| sc-runtime | 1,387 | 1,387 | 0 |
| sc-runtime-db-sqlite | 552 | 1,664 | +1,112 |
| sc-storage | 351 | 357 | +6 |
| sc-transport | 979 | 979 | 0 |
| **Total** | **16,203** | **17,321** | **+1,118** |

The template tree isn't in these counts. sc-cron is 56% of the total; four of its files are over 600 production lines (`worker.rs` 910, `sqlite.rs` 865, `monty_run.rs` 729, `scheduler/run_due.rs` 637).

What the named work changes:

| Change | Production lines |
|---|---|
| SQLite adapter (#249), already in the phase-g figure | +1,118 (measured) |
| sqlx PostgreSQL and MySQL adapters | +420 to +680 (run-lead's estimate) |
| Transaction handle, schema types, template bridges | not estimated |
| sc-cron leaves its SQLite code | up to −1,363 (the four files above), less the new cron rows code (300 or fewer, Rand 2 Dec) |

Named work nets to about zero from the phase-g figure. Reaching 14,583 from 17,321 means removing about 2,700 more lines, nearly all of which would have to come from sc-cron. If the baseline excludes the new adapter crates (Q5), the gap is about 1,600. (Draft 1 also counted about −400 lines from three hexide findings. Those fixes had already landed in phase-f; see 3.4.)

Out of scope for 0.5.0: moving atm-core or sc-agent onto sc-storage; storage extension waves 1 to 4 beyond what cron needs; anything on integrate/phase-f.

## 2. phase-d reconciliation

phase-d (3f0e25b, also PR #135) is a plan and records branch with no code: it changes nothing under `crates/`, `template/` or `tests/`. Its tip is a revert. The full table, one row per item, is Appendix A (171 rows). Totals:

| Group | Rows | Kept | Superseded | Dropped | Undetermined |
|---|---|---|---|---|---|
| Anchors (ANC-001 to 063, ADR-RUN-0011) | 64 | 26 | 1 | 28 | 9 |
| Plan, intent and sprint deliverables | 69 | 17 | 17 | 22 | 13 |
| Records where phase-d states something the newer text lacks | 30 | 10 | 11 | 1 | 8 |
| Crates and directories | 8 | 3 | 1 | 3 | 1 |

**The storage design survived.** Every storage anchor from ANC-021 to ANC-036 is carried by a record on develop:

| phase-d item | Carried by |
|---|---|
| ANC-032, d-5.1: one `Storage<T>` for SQLite, Postgres, MySQL | REQ-STO-0001, REQ-STO-0006, ADR-RUN-0023 |
| ANC-033: one atomic operation on every engine | REQ-STO-0003 (`AtomicStorage::transaction(spec, producer)`) |
| ANC-034: no consumer table in a backend crate | REQ-STO-0002; `CronRow` is defined in sc-cron (REQ-CRON-0022) |
| ANC-022 to 027, ANC-036: channel writer, one write connection, reply after commit, batching, no `spawn_blocking`, panic gives an error | REQ-DBSQ-0006, 0007, 0009 to 0012 |
| ANC-021, 029, 030, 031: cron rows in the app's database, limits kept | REQ-CRON-0022, REQ-RUN-0333 |
| run-d-6, run-d-7, run-d-8: the three engine backends | REQ-STO-0006, REQ-DBSX-0001, REQ-DBSX-0002 |
| ADR-RUN-0020 (38 decisions) | superseded by ADR-RUN-0023 and ADR-RUN-0024 |

**What changed on the way** (superseded): the raw-SQL writer is kept, not retired (REQ-DBSQ-0014); sqlx `query!` is given up (REQ-RUN-0333); transaction-body rules became the application's concern; the `block_on` exception for the writer thread is gone.

**Two cautions on "kept":**

- On develop every carrying storage record is **Proposed**. #243 makes them Active except six, which stay Proposed there: REQ-STO-0003, REQ-STO-0010, REQ-STO-0011, REQ-CRON-0022, REQ-DBSQ-0016, REQ-DBSX-0003, plus ADR-RUN-0022. Bead run-7y72.rec.6 is the activation of those; it waits on run-gh3i.
- The PRD (section 9) still cites ADR-RUN-0020, which exists on no live branch. It should cite ADR-RUN-0023.

**Undetermined items come down to four owner decisions** (Q10 to Q12, and Q3):

- **sc-monty** (ANC-039 to 063 in part, ADR-RUN-0021, d-5.7, d-9.5, d-9.6): only PRD-MONTY items exist; no crate, ADR or REQ.
- **Dependency pins** (ANC-037, ANC-038, d-3.x): PRD-ENG-9 says don't pin; manifests still carry `=` and `~` pins and NFR-RUN-0007 pins rmcp.
- **Legacy `cron.db` import** (d-9.3): ADR-RUN-0023 removes sc-cron's own database; no record asks for an import of existing rows.
- The dropped rows are mostly anchors phase-d itself retired, and process anchors about the phase-d branch and sprint order.

**Recommendation: retire integrate/phase-d and plan/phase-d; never merge them.** Close #135 unmerged with a pointer to this table. The branch is 194 commits behind develop, holds no code, and its storage design now lives in ADR-RUN-0023, ADR-RUN-0024 and the records above. Keep the branch refs (or a tag) so the table's sources stay readable; delete nothing.

What wasn't checked: the table was built by two background passes. I verified the storage rows above against the develop record text myself (REQ-CRON-0022, REQ-DBSQ-0007, REQ-STO-0003). Appendix A ends with the list of rows classified from the inventory's notes alone.

## 3. Bead graph

### 3.1 Crate graph (Hexide plan checks)

Edges at 0.5.0, each with the symbol it carries:

| Edge | Symbol | State |
|---|---|---|
| sc-runtime-db-sqlite → sc-storage | `Storage<T>`, `StorageRow`, `StorageValue`, `Filter`, `StorageError` | in #249 |
| sc-runtime-db-sqlx → sc-storage | same | new crate, run-0m42.4 and .5 |
| sc-cron → sc-storage | `Storage<T>` and the transaction handle; cron row types implement `StorageRow` | new; needs the handle record (run-0m42.7) |
| sc-cron → sc-command | existing | unchanged |
| sc-cron-commands → sc-cron, sc-command | existing | unchanged |
| sc-runtime → sc-transport, sc-command | existing | unchanged |
| sc-config-py → sc-config | existing | unchanged |
| template store crates → the adapters | adapter types | run-0m42.6 |

Sibling edge to keep out: **sc-cron must not depend on sc-runtime-db-sqlite or sc-runtime-db-sqlx.** Port: `sc_storage::Storage<T>`. Adapters: the two db crates. Injection: REQ-CRON-0022 (Proposed) already says it: "The scheduler MUST take its `CronStorage` from the embedding application." So no crate in this repo composes them except the template.

Width and critical path:

- **Width is five** after wave 0: SQLite, sqlx, sc-transport with sc-runtime, sc-config, sc-cron. That's good.
- **The longest path is 12 beads** (3.5) and ends in sc-cron: REQ-STO-0002 amendment → conformance suite → transaction handle → PostgreSQL adapter → MySQL adapter → sqlx `SchemaDriver` (all wave 1) → cron tests on PostgreSQL and MySQL → five more sc-cron beads in series (wave 2). sc-cron is about 60% of the code and its ten beads are one chain, 3 in wave 1 and 7 in wave 2, so **sc-cron has a width of one for the whole phase. That's a finding**, and I have no fix that isn't new process. Splitting sc-cron into crates would be moving code to fit a rule.
- **The SQLite parity gate and the pins are in wave 2**, after the handle and the schema driver, by arch-ai's ruling on Q7 and its 14:33 follow-up. E1 no longer closes early. arch-ai ruled two code waves (3 Dec 15:15): the gate and the pins start from reviewed adapter and contract code, so a writer finding can't force a gate rerun or pins on code that then changes.

### 3.2 Waves as first drafted (replaced by 3.5)

These tables are draft 1's order, kept so the questions in section 7 still read. **The poured graph in 3.5 replaces them.** Known errors in them: the pointer row (the pointers are already corrected in #243 commit 33e9e06), the NFR activation row (NFR-DBSQ-0001 and -0002 are Active in #243), and the wave numbers.

**Wave 0: records. No product code.**

| Bead | Crate | Level | Depends on | Note |
|---|---|---|---|---|
| New: bring the storage records and code onto one branch | repo | fast | Q1 | `docs/sc-storage/`, `docs/sc-runtime-db-sqlx/` and the storage design folder are on develop only; `.raptor/raptor.toml` is on phase-g only |
| run-gh3i with run-gh3i.98 | sc-storage records | hard | none | Mine. Includes the transaction handle's type and bounds, which run-0m42.7 waits on, and what a write through a read-only handle returns |
| New: rewrite the nine sitr pointers to match #249 | sc-runtime-db-sqlite records | fast | none (#249 is merged) | Pointers name `writer/mod.rs`, `writer/batch.rs` and `WriteRequest`; #249 has `writer.rs`, `batch.rs` and `WriteOp` |
| New: activate NFR-DBSQ-0001 and -0002 (Proposed → Approved) | sc-runtime-db-sqlite records | fast | Rand | Owner decision; the gate bead cites them |
| New: cron records for the storage move | sc-cron records | normal | Q3 | REQ-CRON-0020 amendment (approved with v4), REQ-CRON-0021 to 0023 |
| New: NFRs for cron dispatch latency and monty hook time | sc-cron records | normal | Q4 | Needs a threshold only Rand can set |
| Wave-0 steps 3 to 5 of run-lead's plan (Jev corpus, perf pointers, spec gaps) | records | hard | Q6 | Stopped today; restart is Rand's call |
| Baseline measurement at the wave-0 sha | repo | fast | Q5 | hex-lead's collector writes it once |

**Wave 1: SQLite parity, plus the crates that don't touch it.**

| Bead | Crate | Level | Depends on | Note |
|---|---|---|---|---|
| run-0m42.2 (closed) / #249 | sc-runtime-db-sqlite | done | none | Merged to phase-g at 20:45Z (c4d15d0). I didn't check what review it had. |
| run-0m42.3 benchmark gate | sc-runtime-db-sqlite | hard | #249; NFRs Approved | Probe, `storage/campaign.py`, controlled-host run. This is E1. |
| New: hot-path pins for the writer and reader pool | sc-runtime-db-sqlite | fast | run-0m42.3 passing | Section 4. Done the moment the gate passes. |
| run-0m42.7 transaction handle | sc-storage, then sc-runtime-db-sqlite | hard | run-gh3i.98, handle record | Two crates: one bead under each, joined by an edge. Touches pinned code only if the pins land first; order it before the pins or accept one benchmark rerun. |
| run-0m42.4 sqlx PostgreSQL | sc-runtime-db-sqlx (new) | normal | sc-storage | Doesn't need the SQLite adapter |
| run-0m42.5 sqlx MySQL | sc-runtime-db-sqlx | normal | run-0m42.4 | Same crate, chained |
| run-phase-f.rt.w3-transport-dual | sc-transport, sc-runtime | normal | design closed | |
| run-phase-f.config.w3-config-layers | sc-config | normal | design closed | |
| New: cron dispatch benchmark, measured before the rework | sc-cron | normal | wave-0 NFR | Without a "before" number the cron countermetric can't be checked |

**Wave 2: sc-cron on sc-storage.**

| Bead | Crate | Level | Depends on | Note |
|---|---|---|---|---|
| run-phase-f.cron.w3-cron-sqlite | sc-cron | hard | run-0m42.7; Q3; cron records | The bead's design text is v4 and must be replaced if Q3 goes my way |
| run-phase-f.2 remainder, with hex-cron-time, run-g3ej, run-later-hexide.1 | sc-cron, template, sc-runtime-db-sqlite | hard | stop-clock decision | Most of run-phase-f.2 is done. Three parts remain: one injected clock for the stop domain (sc-cron), the app-control contract (template), and writer positive-delay coverage through a timer seam (sc-runtime-db-sqlite). One bead per module. |
| run-0m42.6 template bridges | template | normal | run-0m42.4, .5 | |
| New: hot-path pins for cron dispatch and the monty hook | sc-cron | fast | cron on storage; benchmarks | Section 4 |

**Wave 3 onward: `--aggressive` waves.** Not planned as beads. Each is the list of fix beads from the previous wave's review; I can't write them before the findings exist. "sc-cron focused rework" has no design beyond the beads above (G5).

**FINAL:** decided by the lead with the architect, on the case-study signal (no real bugs in the last wave, no churn reaching dev, under 2% net reduction).

### 3.3 The 22 beads first in run-7y72

| Bead | Wave | Action |
|---|---|---|
| run-gh3i | 0 | keep |
| run-0m42 (parent) | 1 to 2 | keep as the tracker for #240; closes with its children |
| run-0m42.9 | none | closed already |
| run-0m42.3 | 1 | keep |
| run-0m42.7 | 1 | keep |
| run-0m42.4, run-0m42.5 | 1 | keep |
| run-0m42.6 | 2 | keep |
| run-phase-f.rt.w3-transport-dual | 1 | keep |
| run-phase-f.config.w3-config-layers | 1 | keep |
| run-phase-f.cron.w3-cron-sqlite | 2 | keep; redesign per Q3 |
| run-phase-f.hex-cron-store-boundary | 2 | finding, not work: the cron move resolves it; close with that bead |
| run-phase-f.2 | 2 | keep; three parts remain (3.2) |
| hex-cron-errors, run-phase-f.3, hex-cron-events, hex-config-engine, hex-boundaries-facade | none | **closed as already fixed in phase-f** (3.4) |
| run-phase-f.qa.3 | none | **drop**: each wave-3 bead has its own QA check bead |
| run-phase-f.clean, run-phase-f.qa.5 | none | **close**: every child is closed; only the two parents are open |
| run-phase-f.later-spawner | none | P4; deferred as "later" before this phase |

### 3.4 Bead changes made on 3 Dec, on Rand's instruction

Rand asked for every unfinished phase-f bead to move to the phase-g epic, P1 to P4 ranking, and the fewest cross-crate edges. Done in beads; nothing was dispatched, closed or created.

- **Migrated 22 more beads into run-7y72** (label `phase:g`, epic depends on each). The epic now holds 44. They are: run-5htf, run-phase-f.5, run-phase-f.6, run-g3ej, run-later-hexide.1, the three wave-3 QA checks (run-2et1, run-j0ak, run-xv3r), and 14 hexide findings (hex-cron-time, hex-cron-surface, hex-cron-trigger-port, hex-cron-duplicates, hex-config-duplicates, hex-layer-record, hex-runtime-metrics, hex-runtime-fixture, hex-runtime-route-scrape, hex-shared-facts, hex-template-observability, hex-template-ops, hex-template-minors, hex-transport-extensibility).
- **Left on phase-f:** only containers with no open work of their own: the run-phase-f epic, run-phase-f-mvp, run-phase-f.dec, and the six crate feature beads. run-phase-f.consts has 9 of 9 children closed and can be closed by run-lead.
- **Priorities:**

| Rank | Meaning | Beads |
|---|---|---|
| P1 | SQLite parity chain and flaky tests | run-0m42, run-0m42.3, run-gh3i (raised from P2), run-phase-f.2 |
| P2 | sc-cron on sc-storage, new adapters, approved wave-3 features | run-0m42.7, run-gh3i.98 (raised), run-0m42.4, run-0m42.5, cron.w3-cron-sqlite, rt.w3-transport-dual, config.w3-config-layers, hex-cron-errors, run-phase-f.3, hex-cron-events, hex-cron-time, hex-config-engine, run-g3ej (raised), the QA beads |
| P3 | Important findings off the main chains | run-0m42.6, hex-boundaries-facade, hex-cron-store-boundary, hex-cron-surface, hex-layer-record, hex-runtime-metrics, hex-template-observability, hex-template-ops (all lowered from P2), run-5htf, run-phase-f.5 |
| P4 | Minors and items already deferred as "later" | the eight minor findings, run-phase-f.6, later-spawner, hex-cron-trigger-port, run-later-hexide.1 (the last three lowered) |

- **Edges added: two between crates, one inside a crate.**
  - cron.w3-cron-sqlite → run-0m42.7 (sc-cron needs the transaction handle). This rests on Q3.
  - run-0m42.6 → run-0m42.5 (template bridges need both sqlx adapters).
  - run-0m42.5 → run-0m42.4 (same crate, chained).
- **Edges I left alone:** run-phase-f.qa.3 blocks on three crates' wave-3 beads, and each of those also has its own QA check bead. That's the same check twice; I recommend dropping qa.3 (3.3) but didn't remove run-lead's edges.
- **Consequence to know:** the P4 "later" beads are now dependencies of the 0.5.0 epic, so the epic can't close until they're done or dropped. That's Q8.
- **Order change from the tables above:** run-phase-f.2 is P1, so it runs first in the sc-cron chain, before the storage move, not after it. Deterministic tests first also make the move checkable.

Not in the original 22 but needed, and now in the epic: run-g3ej and run-phase-f.hex-cron-time. run-gh3i.98 is covered by its parent run-gh3i.

**Correction after draft 1.** Draft 1 treated every open phase-f finding bead as remaining work. That was wrong: phase-f fixed most of them in waves 1 and 2 and left the finding beads open.

- **17 finding beads closed as already fixed**, from bead state, not from the code.
- **run-qa then checked each at the phase-g head: 14 landed, 3 did not.** Reopened with work remaining: hex-cron-duplicates, hex-cron-surface, hex-config-duplicates. They are in the graph (3.5). The 14 that stay closed: hex-cron-errors, run-phase-f.3, hex-cron-events, hex-config-engine, hex-runtime-metrics, hex-runtime-route-scrape, hex-runtime-fixture, hex-template-observability, hex-template-ops, hex-template-minors, hex-layer-record, hex-boundaries-facade, hex-shared-facts, run-phase-f.5.
- **Open findings that are real:** hex-cron-store-boundary (the cron move), hex-transport-extensibility (transport-dual), hex-cron-time and hex-cron-trigger-port (deferred parts), run-phase-f.6 (one sentence in a doc).

**Structure.** See 3.5.

### 3.5 The graph as poured (3 Dec, after two review rounds)

Rand said agents could pour beads for phase-g. I followed the hexide-planning skill's loop: one planner per module writes the briefs, independent reviewers read them, planners fix. Two planner rounds, two review rounds and a fix pass ran. Review 1 filed about 60 findings and planner round 2 answered them. Review 2 (five reviewers: requirements, ADRs and hexide) read the round-2 briefs and filed 68 findings, 1 blocking and 39 important; several are the same defect seen by two or three reviewers. I fixed the edges and decisions; four planner agents fixed the brief text. **The fix pass was not reviewed again.**

Structure follows hexide-bd #30:

- **Modules:** one descriptor bead each under the epic `run-7y72`, with the paths a dev may edit and the commands to run in its metadata: `.sqlite`, `.sto`, `.sqlx`, `.cron`, `.rt`, `.xport`, `.config`, `.tmpl`, `.rec` (records).
- **Waves:** a wave is one review cycle, not one dependency step (Rand via arch-ai, 3 Dec 15:03). Dependent beads sit in the same wave and are done in edge order. `run-7y72.w0`, `.w1` and `.w2` exist and every work bead is a child of its wave.
- **Every work bead** has one `stage:` label, `module:<short>`, `wave:<n>`, `level:` and `metadata.phase=g`. The brief is in the bead's design field: module and paths, the owner's words, records, numbered tasks, signatures for new public items, sources to copy, commands, and what the closing report must state.
- **Review beads, one pair per code wave:** `run-7y72.w1.1` and `.w2.1` (hexide review), `.w1.2` and `.w2.2` (quality-mgr light QA), each blocked by every work bead of its wave.
- **Parallel work inside a wave** (Rand via arch-ai, 3 Dec 15:06 and 15:08): agents work in parallel worktrees that merge into the wave's worktree, with no PR per bead; one dev agent may run several beads through subagents. Where a module has beads that no edge orders, they sit under one parent bead whose text makes its owner coordinate the children and merge their worktrees: `run-7y72.w1.3` (SQLite: sqlite.1 beside the chain), `run-7y72.w1.4` (sc-storage: run-0m42.7 beside sto.1), `run-7y72.w2.3` (template: tmpl.2 beside tmpl.3). In wave 0 the wave bead is that parent for the eight record beads. No owner is set.
- **Post-mortem:** `run-7y72.pm`. Findings will block it as they are filed.
- **Decisions:** 2 open (34 before arch-ai ruled ten, Rand decided three and accepted nineteen recommendations), under `run-7y72.dec`. #30 puts decision beads directly under the phase bead. bd refused that for those a work bead waits on (it counts parent and child as a dependency, and the epic depends on the work beads), so all of them stay under one parent.

52 beads: 12 records beads (10 in wave 0), 35 dev beads, 5 review beads (sqlite.5 and the four wave reviews). Three were added on 3 Dec 16:00 from accepted decisions (7.0) and are not in the table below. The three parent beads above are not counted.

| Wave | Beads, by module, in edge order |
|---|---|
| 0 | **records (9, parallel):** run-gh3i; rec.1 multi-listener ADR; rec.2 stop clock and `CronStorage` stop mode; rec.4 hot-path marker ADR; rec.5 sqlx public surface; rec.6 activate the Proposed records (P1); rec.7 cron REQs cited by code; rec.8 config layer amendment; rec.9 REQ-STO-0002 amendment, only if dec.30 says so |
| 1 (23) | **sc-storage:** sto.2 conformance suite → run-0m42.7 transaction handle and sto.1 schema types (parallel) → sto.3 schema registration. **SQLite:** sqlite.1 verify pointers (parallel); sqlite.5 hexide review of the merged adapter → sqlite.2 timer seam test → sqlite.7 run the conformance suite → sqlite.4 `AtomicStorage` → sqlite.6 `SchemaDriver` on the writer thread. **sqlx:** run-0m42.4 PostgreSQL adapter → run-0m42.5 MySQL adapter → sqlx.1 `SchemaDriver` for both. **sc-cron:** cron.1 dispatch and Monty benchmark with baseline → hex-cron-time → run-g3ej stop-domain clock. **sc-transport:** run-5htf rustdoc links → xport.1 endpoints as data. **sc-runtime:** rt.w3-transport-dual. **sc-config:** hex-config-duplicates → config.w3-config-layers. **template:** tmpl.1 app-control contract without the 60 s clock (P1). **records:** rec.3 cron NFRs (needs cron.1's numbers). Then the hexide review and light QA. |
| 2 (13) | **SQLite:** **run-0m42.3 benchmark gate** (P1) → sqlite.3 writer and reader pins. **sqlx:** sqlx.2 sqlx campaign (after the gate). **sc-cron:** **cron.w3-cron-sqlite, the storage move** → cron.3 `CronStorage` tests on PostgreSQL and MySQL → hex-cron-surface → later-spawner (P4) → hex-cron-duplicates (P4) → hex-cron-trigger-port (P4) → cron.2 dispatch and Monty pins. **template:** tmpl.2 template side of dual transport and tmpl.3 daemon builds `CronStorage` and registers the cron schema (parallel) → run-0m42.6 template bridges (dec.35 decided, 7.0). Then the hexide review and light QA. |

Beads in different modules also wait on each other inside a wave (for example sqlite.7 on sto.2, the sqlx adapters on run-0m42.7). The edges order them; the agents coordinate through the wave worktree. The edges are the ones review 2 left; this regrouping changed none.

Critical path, in beads: to the gate, 6 (rec.9 → sto.2 → run-0m42.7 → sqlite.4 → sqlite.6 → run-0m42.3). To the end, 12 (rec.9 → sto.2 → run-0m42.7 → run-0m42.4 → run-0m42.5 → sqlx.1 → cron.3 → hex-cron-surface → later-spawner → hex-cron-duplicates → hex-cron-trigger-port → cron.2). In review cycles: records, then two.

Wave 1 holds 23 beads from nine modules in one review. arch-ai ruled against splitting it after the sc-storage chain into a fourth wave (3 Dec 15:15).

Fix beads for a wave's findings are poured into the next wave (ADR-HXB-0001). Wave 2's findings have no next wave in this graph; a wave 3 gets poured when they exist.

What the graph shows:

- **Ready now:** tmpl.1, cron.1, rec.1, rec.4, hex-config-duplicates, run-5htf, and the review sqlite.5.
- **Two decisions are still open** (7.1). rec.2 waits on both, so wave 0 can't fully finish without them.
- **sc-cron is serial for ten beads.** The storage move is its fourth and opens wave 2. Its tests register the cron schema, so it needs schema registration in sc-storage and the SQLite `SchemaDriver`, which follow `AtomicStorage`, the conformance run and the timer seam in the same crate (all wave 1).
- **The planned size change is still about zero** (section 1). The graph has no bead that removes the 2,700 lines the target needs; those would have to come from review findings.

What the reviewers found that changed the plan:

- **Dual transport contradicts three Active ADRs** (ADR-RT-0001, ADR-TRN-0002 decision 10 "The transport dual-bind question is closed.", ADR-RUN-0201 one listener). rec.1 writes the amending ADR; transport work waits on it.
- **The stop-clock work needs ADR-RUN-0018 amended** (it requires a real stop clock independent of the schedule clock). rec.2.
- **Schema registration and the conformance suite had no bead.** Now sto.1, sto.3, sto.2, sqlite.6, sqlite.7, sqlx.1.
- **ADR-RUN-0023 decision 11** puts the `CronStorage` adapter tests in sc-cron with a dev-dependency on each adapter. That is a test-only edge from sc-cron to the adapter crates; 3.1's "must not depend" holds for the production build only.

What review 2 found that changed the graph:

- **The cron storage move could start before the things its tests call existed.** It now waits on sto.3, sqlite.6 and rec.2 directly. cron.3 and tmpl.3 now wait on the sqlx `SchemaDriver`.
- **The PostgreSQL and MySQL cron tests sat behind three optional P4 beads.** cron.3 now follows the storage move directly.
- **Two records disagree on who implements `register_schema`.** REQ-DBSQ-0016 and REQ-DBSX-0003 say the adapter; ADR-RUN-0024 decision 1 and REQ-STO-0011 say sc-storage, with adapters implementing `SchemaDriver` only. New decision dec.33; it blocks the activation bead rec.6.
- **Two briefs replaced an Active acceptance test with an easier one** (the sqlx pool-deadline test, REQ-DBSX-0002). The briefs now keep the record's test; changing it is part of dec.29.
- **The dual-transport brief contradicted two more Active ADRs** (ADR-RT-0004, ADR-RT-0005), moved endpoint resolution after the lock, and needed a dependency NFR-RT-0003 forbids. rec.1's scope is widened and the brief corrected.
- **Three tests had no way to be deterministic as written** (conformance deadline and two-producer tests, the cron two-writer tests, the template readiness-line test). Two are now decisions (dec.30 widened, dec.34 new); the third has a stated form.
- **The benchmark gate bead could not do its task inside its paths.** `scripts/benchmark/check_gate.py` is added to the sqlite module's paths.
- **What the generated store crates hold is undecided in the records** (ADR-RUN-0303 decision 1). New decision dec.35 blocks run-0m42.6.

Edges I removed because they would have decided an open question: cron.1 → dec.4 (measuring needs no threshold), sqlite.4 → sqlite.3 (decides dec.7), sqlite.5 → dec.2, run-0m42.6 → tmpl.1. sto.1 and run-0m42.7 are unchained in sc-storage: they share only export lines in `lib.rs`, and now sit under the parent bead `run-7y72.w1.4`.

Plan checks, run by hand (the skill's checker isn't installed here):

| Check | Result |
|---|---|
| C1 phase file parses | **Fail.** No `.atm-bd/phase-g.toml`: the template isn't written (atm-bd abd-kof). The lead is decided (7.0). |
| C2 phase bead | Exists as `run-7y72`, not `run-phase-g`. |
| C3 anchors | Candidates A to F only; none locked. |
| C6 no two modules edit one path | **Four overlaps:** `scripts/benchmark/storage` (sqlite, sqlx); the `implements` pointer folder (cron, sqlite); `CHANGELOG.md` (cron, rt, rec); `Cargo.toml` and `Cargo.lock` (sqlx, tmpl, sqlite, sto). |
| C7, C8 waves and parents | Waves 0, 1 and 2 and the post-mortem exist; every work bead is under its wave. Thirteen of them sit one level down, under a parallel-work parent bead (Rand, 15:08); the skill text for that shape is being written by hex-lead. |
| C9, C10 briefs | **Partly.** Written in the design field for the dev and review beads; reviewed twice, last fix pass unreviewed. The record beads have only a task description: my earlier "written for every work bead" was wrong. Wave 0 ran on one common brief plus each bead and its decision. |
| C12, C13 edges | `bd dep cycles` reports none; `bd ready` lists the seven beads above. Review 2 found nine missing edges; all are added. |
| C14 review beads | Waves 1 and 2 have both. No finding exists yet, so there is no `related` link to check. |
| C15 stage and phase | Labels and `metadata.phase` are set; the phase file half fails with C1. |

Not owned by any module: `crates/sc-cron-commands/README.md` line 31 and `tests/integration/release/test_standard_cron_commands.py` use `SqliteScheduleStore`, which the cron storage move removes. A planner reported them; I didn't re-read them. They need a module or a bead.

### 3.6 Wave 0 results (3 Dec, branch `records/phase-g-w0`)

One agent per bead, each in its own worktree, merged into the wave branch; I reviewed meaning and sent three back. Raptor on the merged branch: 536 diagnostics, the same as before the wave by rule and record (my run); 69 records import, 8 more than before.

| Bead | Records | Jev (3 runs) | Left open |
|---|---|---|---|
| rec.1 | ADR-RUN-0205 new (Proposed); amended REQ-RUN-0205, REQ-TRN-0001 (option C), REQ-RT-0001, REQ-RT-0005, NFR-RT-0001 (`ServeLimits`); amended-by lines on ADR-RUN-0201, ADR-TRN-0002, ADR-RT-0001, -0004, -0005 | ADR-RUN-0205 passes. The five amended REQ/NFR records can't be judged: each already lacks a `Version` line, and no source gives a number. | No record names the error for `endpoint` and `endpoints` both set, a comma in a UDS path, or an unparseable duration. |
| rec.5 | REQ-DBSX-0004 new (Proposed): `PostgresDatabase`, `PostgresDatabase::open`, `PostgresOpenOptions`, pool deadline | Passes | MySQL names (casing `MySql` or `Mysql`); the lock-wait option's name; the retry count option; `open`'s first parameter; error mapping names; whether a retry may wait. **The bead stays open.** |
| rec.7 | REQ-CRON-0007, -0013, -0014, -0015, -0017, -0018 new (Proposed) | All pass with their committed definitions files. Without them REQ-CRON-0013 and -0018 fail (0.53, 0.54). | Two behaviours the code has but the crosswalk doesn't describe were left out (`set_enabled` changes only the flag; no change when a listed name isn't active). |
| rec.8 | ADR-CFG-0004 item 2, REQ-CFG-0005 item 2 (four public builders), REQ-CFG-0007 criterion 4 | None can be judged: the ADR's file isn't indexed and Raptor finds no MUST statement in the two REQs. | |
| rec.9 | REQ-STO-0002: the row-type MUST NOT leaves out items behind feature `conformance` | **Does not pass repeatably.** Four gates of three runs on the same text gave statement 8 ("An adapter crate MUST quote every table name that it places in SQL."), question term, medians 0.62, 0.58, 0.64, 0.58 against the 0.6 threshold. Jev's diagnostic names no term ("none" at 0.66 to 0.68). Four older statements were reworded; I read the obligations as unchanged, and Rand hasn't confirmed that. | No edit without a named term. **The bead stayed open when this table was written; it closed on its own change at 16:45 (7.4).** |
| w0.1 | REQ-CFG-0010 item 5 and criterion 8 without `with_home_var` | Can't be judged: the record has no MUST line. | The CHANGELOG sentence is corrected with the code on phase-g, not here. |

The lead's own 3-run gate at 340b31e: ADR-RUN-0205, REQ-DBSX-0004 and the six REQ-CRON records pass (lowest median 0.61, REQ-CRON-0013); REQ-STO-0002 fails as above. Raptor on the merged branch: 536 diagnostics, none added or removed.

Not run: rec.2 (dispatched 16:20 after dec.14 closed; stop clock only), rec.6 (waits on run-gh3i), rec.4 (held: Rand reopened hot-path enforcement, Q30). Seven `.sc/judge-jev/<id>.definitions.ttl` files are new; the repo had none before.

Also not owned: `tests/contracts/phase-c/projection_tests.rs` line 72 and the same release test at line 184 set `DaemonConfig.endpoint_flag`, which dual transport renames.

Left open by the fix pass because no record gives the answer: the id and text of the generation error for cron with no database (REQ-RUN-0333 names the error only); where `SC_ENDPOINT` is read once `resolve_endpoints` exists (put to rec.1); how the old generated stores are driven for the sqlx benchmark (put to dec.31).

Three briefs are not in the design field, because that field holds a design you approved: cron.w3-cron-sqlite (v4), rt.w3-transport-dual and config.w3-config-layers. For those, the current brief is the note headed `PROPOSED BRIEF v3`. For the cron one, which holds is Q3.

### 3.7 Wave 1 state (3 Dec, 18:05)

- Wave-1 code branch `wave/phase-g-w1` is local (head de8d7d2), not pushed. It goes to `integrate/phase-g` as one PR at wave end, after the hexide review (run-7y72.w1.1) and the quality-mgr review (run-7y72.w1.2).
- Closed: run-7y72.tmpl.1 (lint 16 steps and test 21 steps pass at 5b605cc, re-run by the lead), run-7y72.sqlite.1, run-7y72.sqlite.5 (adapter review; it filed run-7y72.sqlite.8 to .15), run-5htf.
- Merged, not closed: run-phase-f.hex-config-duplicates (79a2269); run-7y72.cron.1 harness (e7a5144; no baseline: this session is not the controlled host).
- In work: runl on run-7y72.xport.1, then run-phase-f.rt.w3-transport-dual, then run-jqau. runs on run-7y72.sqlite.8 and .9, then run-0m42.7, then run-7y72.sqlite.4. runt on run-7y72.w1.7, then run-phase-f.config.w3-config-layers, then run-phase-f.hex-cron-time. The lead's subagents on run-7y72.sto.2, run-7y72.sqlite.2, run-7y72.sqlite.11 to .15.
- New beads: run-7y72.w1.6 (cron generation-fence design), run-7y72.w1.7 (cron release-evidence contract and the check_gate.py user-and-host check), run-7y72.sqlite.8 to .15. run-0m42.3 (gate) depends on sqlite.8 and .9. run-7y72.sqlite.10 is deferred until the gate campaign shows a deficit.
- Edge removed: run-phase-f.hex-cron-time no longer depends on run-7y72.cron.1 (the baseline is measured at a fixed commit).
- Dispatch rule (Rand via arch-ai, 18:00): the lead keeps each working agent at two assigned, not started tasks, and checks at least every 20 minutes and after each close.
- Rand: hung tests are prohibited by design, as flaky tests are.

## 4. Hot paths

A hot path exists only once a benchmark does (ADR-HXB-0002), so each pin follows its benchmark. Function names are from phase-g c4d15d0. ADR-HXB-0002 is a hexide-bd record; the marker rule for this repository is bead run-7y72.rec.4 (waits on decision dec.19).

| Path | Functions | NFR | Benchmark | Pin lands |
|---|---|---|---|---|
| SQLite writer | `batch.rs`: `writer_thread`, `collect_batch`, `process_batch`, `run_execute_group`, `commit_and_reply`; `async_impl/submit.rs`: `write` | NFR-DBSQ-0001 (Active in #243) | run-0m42.3 (wave 2) | run-7y72.sqlite.3, wave 2, after the gate |
| SQLite reader pool | `reader_pool.rs`: `reader_loop`; `async_impl/submit.rs`: `read` | NFR-DBSQ-0002 (Active in #243) | run-0m42.3 (wave 2) | run-7y72.sqlite.3, wave 2, after the gate |
| Cron dispatch | `scheduler.rs`: `Scheduler::run_due`; `scheduler/run_due.rs`: `drive`, `launch_row`, `store_next_before_launch`, `collect_runs` | none (run-7y72.rec.3) | run-7y72.cron.1, wave 1 | run-7y72.cron.2, wave 2, last sc-cron bead. Pinning before the move would make the move itself a hot-path change. |
| Monty hook | `hook.rs`: `invoke`; `monty_host.rs`: `invoke`; `monty_run.rs`: `drive_feed`; `scheduler/run_due.rs`: `run_monty_due` | none (run-7y72.rec.3) | run-7y72.cron.1, wave 1 | run-7y72.cron.2, wave 2, last sc-cron bead |

- **The function lists are candidates, not a ruling.** I picked them by reading names, not by profiling. The benchmark bead should confirm which functions the measured time is in, and pin those.
- **Order of run-0m42.7 against the SQLite pins:** the handle changes writer code. Either it lands before the pins, or the pins land first and the handle carries one benchmark rerun. **Ruled by arch-ai, 3 Dec 14:15: handle, then gate, then pins.** My recommendation had been pins first: it's what "low churn once proven" means, and the rerun is cheap next to an unprotected writer. The hexide reviewer of the briefs took the other view: handle, then gate, then pins, so the gate measures the code that ships. Both are in decision dec.7; the graph encodes neither (I removed the planner's edge that would have decided it).

## 5. Case-study instrumentation

| What | Where it happens | Who | Gap |
|---|---|---|---|
| Wave-0 sha | The commit phase-g is at when wave 0 ends; `baseline.json` is written once from it (REQ-HXB-0006) | hex-lead's collector | Which commit counts as "today's code" is Q5. run-lead's wave-0 plan names integrate/phase-f as the base. |
| Per-wave base | `base_commit` in each wave task bead's metadata, set when the worktree is cut | lead | none |
| `hexide-lite`, `wave:<n>`, `level:*` | At pour | lead | `level:` has no assignment rule (G3) |
| `class:*`, reviewer, repeated, blocking, declined, `claimed_lines` | At triage of each finding | not stated; I assume the architect, since both results come to the architect | G6 |
| Fix-to-finding link | `bd dep add <fix> <finding> -t related` at pour of the next wave | lead | Whether `bd show` lists it on both beads is unchecked (wave-flow says so too) |
| Wave-end message | Lead sends both results (light QA, hexide review) to the architect | lead | Who runs the collector for `wave-<n>.json`, and on what trigger, isn't written (G7) |

I propose no new artifact. Everything above is in the approved case-study plan or REQ-HXB-0006.

## 6. hexide-lite gaps

| # | Gap | What I assumed |
|---|---|---|
| G1 | No document describes phase planning by an architect under hexide-lite. The standing architect role is on hexide branch `docs/hexide-architect-role` (Proposed, unmerged); the hexide-bd architect is the swarm's per-wave role. | I followed the hexide repo's pattern, defaults and plan checks, and the unmerged role file's first check and plan review. |
| G2 | hexide-lite wants one feature bead per crate under the phase root, ids `<root>.<short>`. run-7y72's beads are flat dependencies with ids `run-phase-f.*` and `run-0m42.*`. | Overtaken: hexide-bd #30 (merged 3 Dec 21:16Z) fixed the structure, and the graph now follows it (3.5). Existing beads keep their ids. Whether `hexide-close.py` works on beads whose ids don't start with the phase id is still unchecked. |
| G3 | `level:` (fast, normal, hard) appears in wave-flow but has no rule for assigning it or for which agent each level maps to. | I assigned by judgement: hard for new public contract, concurrency or benchmark work. |
| G4 | `--aggressive` is named in the brief and the case-study plan. I found no definition of it in hexide-lite or wave-flow. | A hexide review told to report simplifications as well as violations. Unconfirmed. |
| G5 | "sc-cron focused rework" (case-study stream 3) has no design. | Only the named beads are planned; the rest comes from review findings. |
| G6 | Who sets the finding class labels isn't stated. | The architect, at triage. |
| G7 | Who runs the collector at wave end, and the trigger, aren't stated. | hex-lead, on the lead's wave-end message. |
| G8 | No cap on FINAL rounds (wave-flow lists this as open). | None assumed. |
| G9 | One open bead per crate makes sc-cron serial for the phase (3.1). | Followed as written. |
| G10 | Records and code for one feature sit on different branches, and hexide-lite says nothing about where records land during a phase. | Q1. |
| G11 | A wave with no product code (wave 0) has no hexide review to run; hexide-lite describes only code waves. | Records waves use the records-PR gate from the 3 Dec 00:30 ruling. |

## 7. Open questions

Split as arch-ai asked (3 Dec 13:51). List 1 is for Rand: scope, public names, records that change what an Active record requires, and the size target. List 2 is for arch-ai to rule as architect: ordering, bead structure and test approach. The sorting is mine; move a row if it is in the wrong list. Q numbers are the table below; `dec.N` is bead `run-7y72.dec.N`, which holds the question, what depends on it and a recommendation.

### 7.0 Decided by Rand, 3 Dec 15:45 (relayed by arch-ai)

| Item | Decision |
|---|---|
| dec.13 lead | pyr leads phase-g until 0.4.0 publishes; run-lead takes over after publish. |
| dec.35 generated store crates | "yes, app-specific crates holding schema and structs." The briefs of run-0m42.6 and sqlx.2 are not yet rewritten for this. The words don't say how the old generated stores are driven for the sqlx benchmark, or where REQ-RUN-0333's engine feature goes. |
| Q4 (dec.4) cron and Monty threshold | Maintain performance: no slower than the wave-0 measurement. rec.3 writes the NFRs with cron.1's numbers. |
| run-pxqb, REQ-TRN-0001 | Option C: reject non-UTF-8 Unix socket paths with `InvalidEndpoint`. |

**Decided by Rand, 3 Dec 16:12 (relayed by arch-ai):**

| Item | Decision |
|---|---|
| Q31 definitions | "I approve record definitions that only describe existing behaviour; obligation changes go to him." |
| dec.14 stop clock | "include an injectable clock for testing, the real clock in production; the stop-clock work is in 0.5.0." rec.2 amends ADR-RUN-0018 and REQ-CRON-0020; run-g3ej implements it. |
| dec.28 commit hook | Approved direction: "admission/stop becomes part of the write operation (an engine-neutral generation fence in the write transaction, as atm-core's cron fence does: SELECT generation, active), which signals cron, replacing SQLite's commit hook; the cron move's author writes the short design into the records." New bead `run-7y72.w1.6` holds that design; it blocks the cron storage move. |

**The rest of the list, accepted (arch-ai, 3 Dec 16:00):** "Rand answered the six exceptions I listed and objected to none of the other 7.1 recommendations", so each recommendation is the decision. Closed on that basis, with the recommendation in the bead's close reason: dec.1, 3, 5, 6, 10, 11, 12, 16, 17, 20, 21, 22, 23, 25, 26, 29, 30, 32, 33. Q13 (close #135, retire the phase-d branches) and rec.1 (the multi-listener ADR amends three Active ADRs) stand the same way; I have not yet closed #135.

Three decisions made new work: `run-7y72.w0.1` (amend REQ-CFG-0010, dec.32), `run-7y72.w1.5` (ADR for the public Spawner port, dec.26; ADR-RUN-0013 decision 4 still binds it), `run-7y72.w2.4` (loosen dependency pins, dec.11; no module owns every manifest and NFR-RUN-0007 needs amending first, so it is not ready). None has a brief yet.

Points the accepted recommendations leave unstated: how a generic conformance function forces a constraint failure, a deadline and a two-producer conflict without a wait (dec.30); whether a retry after a serialization failure may wait at all (dec.29, ADR-RUN-0011). For the REQ-DBSX-0002 pool test I took the stricter reading: the Active held-pool test stays and a signal ends it.

**Lead and dispatch (arch-ai, 3 Dec 16:00):** leading includes dispatch. Wave 0 is dispatched now. The rest of wave 1 is dispatched once wave 0's records land. No phase file until atm-bd abd-kof's template exists; the wave is run by hand and C1 is a known gap.

### 7.1 Still open: only Rand can answer

Open now, one line each. Wave-0 points not listed here are in 3.6.

- Cron fence (ADR-RUN-0027, written, not merged): where the grace and cleanup deadline check goes; signal form; cooperative or legacy mode; interrupt of a blocked storage call; refusal value; scope of fenced writes; REQ-CRON-0022 "lower than" against "not equal".
- Spawner port (ADR-RUN-0026, Proposed): generic or trait object; type of expiry; sync entry point name and signature; process.rs sites.
- Transport: the error when both `endpoint` and `endpoints` are set (the lead recommends the existing `InvalidEndpoint`).
- run-gh3i.9: what replaces "verified by reading `crates/sc-storage/src/lib.rs`" in REQ-STO-0001.
- Whether run-0m42.7 may be coded while REQ-STO-0003 is Proposed.
- Active records that fail the Jev gate, untouched: REQ-DBSQ-0014 (lowest 0.30), REQ-STO-0012 (lowest 0.24). Proposed: REQ-STO-0003 passes thinly (lowest median 0.64).
- Q30 (hot-path enforcement) reopened by Rand; run-7y72.rec.4 is held.

### 7.2 List 2: ruled by arch-ai, 3 Dec 14:15

Source: `share/sc-ai/rulings-1120.md`, section "14:15 (3 Dec)". Each ruled decision bead is closed with the ruling as its reason, and the ruling is in the notes of each bead that waited on it. The briefs were not rewritten for the rulings.

| Item | Ruling |
|---|---|
| Q2 (dec.2) | #249 gets a hexide review (sqlite.5, wave 1) before the benchmark gate |
| Q7 (dec.7) | Transaction handle, then benchmark gate, then pins. Pinning first would force a costly benchmark rerun when the handle lands |
| Q8 (dec.8) | run-phase-f.clean and qa.5 closed; qa.3 dropped from phase-g; the P4 "later" beads are out of the epic's close condition |
| Q9 (dec.9) | Follow the standing hexide architect role (randlee/hexide #6) until you rule |
| dec.15 | sqlx tests run on real PostgreSQL and MySQL; each test creates and drops its own uniquely named database or schema; signal-driven, no sleeps |
| dec.18 | Extend the existing `TestWait` trait with a reply-wait method; no new type |
| dec.19 | **Changed from my proposal.** Pointers follow the Raptor contract: one `.raptor/implements/<NFR-ID>.toml` per record, one pointer row per pinned function, the hot-path flag per REQ-RAP-0018 |
| dec.27 | The sc-runtime and template beads land as adjacent layers of one stack, gate on the top; the timeout test uses a controlled time seam |
| dec.31 | Same run count as atm-core's harness defaults at 08db61f4; pass when the median is at least atm-core's on the same controlled host |
| dec.34 | The two-writer signal hook is behind the `test-utils` feature, not public API |
| Path overlaps | One owning module per shared path, others order by edge: sqlite owns `scripts/benchmark/storage`; transport-dual writes `CHANGELOG.md` first and the cron move waits on it; sqlx owns `Cargo.toml`. `Cargo.lock` can't have one owner, since any dependency change rewrites it |
| Unowned files | `crates/sc-cron-commands` and `tests/integration/release` now belong to cron; `tests/contracts/phase-c` to the template |
| sto.1 with run-0m42.7; decisions under `run-7y72.dec` | Accepted |

Not ruled, and still open: how the old generated stores are driven for the sqlx benchmark (it was a late addition to dec.31).

### 7.3 Questions as first written

| # | Question | Recommendation |
|---|---|---|
| Q1 | Storage records are on develop; the code and `.raptor/raptor.toml` are on phase-g. Where do records land during 0.5.0? | Merge develop into phase-g once now (25 commits), then land 0.5.0 records on phase-g with the code they govern. (Now 25 behind, 146 ahead.) Pointers can't validate across branches. |
| Q2 | #249 merged at 20:45Z while this plan was being written; an hour earlier it showed no review decision. Did it get a hexide review? | If not, run one at c4d15d0 before the benchmark gate starts, since the pins will freeze this code. |
| Q3 | The approved cron design (v4, 2 Dec) writes SQL text through `SqliteWriter::execute` and puts a cron adapter in `sc-runtime-db-sqlite/src/cron.rs`. The brief says "sc-cron on sc-storage". Which holds? | sc-storage. REQ-CRON-0022 (Proposed, in #243) already requires it: `CronRow` in sc-cron, `CronStorage` over `Storage<CronRow>`, taken from the embedding application. v4 puts a cron table inside the adapter crate, which REQ-STO-0002 forbids. Activating #243 settles this; the bead's v4 design text then needs replacing. |
| Q4 | Cron dispatch and the monty hook have no NFR and no number. What is the threshold? | "No slower than the value measured at the wave-0 sha on the controlled host", with the measurement taken in wave 1 before the cron move. |
| Q5 | Which commit and which crates are the size baseline? 15,856 and 16,753 are both on file; #249 alone adds about 1,400 net. | Baseline is phase-g before #249, measured by the collector. Report two figures: crates that existed at baseline (the target applies here) and the whole workspace. |
| Q6 | "Records judge-jev-passing": 7 of 28 pass in the three crates checked, and single-obligation statements scoring under 0.6 are held as a calibration question. Does 0.5.0 wait for the whole corpus? | No. Gate 0.5.0 on the records that 0.5.0 changes or pins (storage, sqlite, sqlx, cron). Report the rest as a count. |
| Q7 | SQLite pins before or after the transaction handle (run-0m42.7)? | Pins first; the handle carries one benchmark rerun. |
| Q8 | Close run-phase-f.clean and qa.5, drop qa.3 and later-spawner, merge run-phase-f.3 into hex-cron-errors? | Yes to all (3.3). |
| Q9 | Is the unmerged hexide architect role (G1) the one I should follow? | Yes, until it merges or you say otherwise. |
| Q10 | Is sc-monty (a separate crate holding the one Monty implementation) in 0.5.0? phase-d planned it; only PRD-MONTY items exist today. | Not in 0.5.0. It adds a crate while the phase is trying to shrink, and the monty hook gets pinned in sc-cron this phase. Revisit after FINAL. |
| Q11 | PRD-ENG-9 says don't pin consumers' dependencies, but manifests have 16 `=` or `~` pins and NFR-RUN-0007 pins rmcp. Fix in 0.5.0? | Yes, as one P3 bead: loosen the pins and amend NFR-RUN-0007. No checker and no `.sc-runtime/` metadata file unless you name a consumer for them. |
| Q12 | When sc-cron drops its own `cron.db`, do existing schedule rows need an import path? No record asks for one. | Ask the one known consumer (beads-cache) before the cron move; if it has rows worth keeping, add a REQ, otherwise document the break. |
| Q13 | Close #135 and retire the phase-d branches (section 2)? | Yes. Close unmerged; keep the refs. |

Decisions filed after draft 2, by the planners and by me. Each is a bead under `run-7y72.dec`; the bead has the question, what depends on it and a recommendation.

| Bead | Question | Work that waits |
|---|---|---|
| dec.13 | Who leads the phase-g waves (the phase file's lead key) | the phase file; dispatch |
| dec.14 | Stop-clock decision for the remaining clock work | rec.2, run-g3ej |
| dec.15 | Which database the sqlx adapter tests run against | run-0m42.4, sqlx.2 |
| dec.16 | What `insert` on the transaction handle returns for a stored key | run-0m42.7 |
| dec.17 | Rust shape of `SchemaSpec`, `UpgradeStep`, `StorageEngine` | sto.1, sto.3 |
| dec.18 | Signature of the timer seam for the blocking reply wait | sqlite.2 |
| dec.19 | Layout of sitr pointer files for per-function pins | rec.4 |
| dec.20 | Write REQ-CRON-0007/0013/0014/0015/0017 or remove the citations from code | rec.7, hex-cron-surface |
| dec.21 | Is the cron `Scheduler` generic over `ScheduleStore` or `CronStorage` after the move | cron storage move |
| dec.22 | Public `applied_variable` builder or `attribute(Source::env)` for layer consumers | rec.8, config-layers |
| dec.23 | Serde form and field types of `ServeLimits` | transport-dual |
| dec.25 | Shape of the cron Trigger port | hex-cron-trigger-port |
| dec.26 | Shape of the cron Spawner port (ADR-RUN-0013 decision 4 constrains it) | later-spawner |
| dec.27 | How sc-runtime and template beads land a signature change without a red branch | transport-dual |
| dec.28 | What replaces the SQLite commit-hook admission and interrupt under `CronStorage` | rec.2 |
| dec.29 | Public names and options of the sqlx adapters | rec.5 |
| dec.30 | Where the conformance suite's row types live (REQ-STO-0002 against REQ-STO-0006) | sto.2 |
| dec.31 | Run count and comparison rule of the storage campaign | run-0m42.3 |
| dec.32 | Restore `StandardContext::with_home_var` or amend REQ-CFG-0010 | none yet |

dec.24 was closed: the code answered it. Review 2 added dec.33, dec.34 and dec.35 (in 7.1 and 7.2).

### 7.4 Rulings of 3 Dec, 16:12 to 18:00 (Rand, relayed by arch-ai)

| Time | Ruling |
|---|---|
| 16:12 | Q31 approved: Rand approves record definitions that only describe existing behaviour; obligation changes go to him. |
| 16:12 | dec.14: an injectable clock for tests, the real clock in production; stop-clock work is in 0.5.0 (ADR-RUN-0025). |
| 16:12 | dec.28: admission and stop become part of the write operation: an engine-neutral generation fence in the write transaction replaces SQLite's commit hook. |
| 16:20 | MySQL record mirrors the PostgreSQL record; "land" means merged into the wave branch, pushed and reviewed by the lead; devs are the lead's subagents plus runl, with runs and runt after the 0.4.0 publish. |
| 16:45 | rec.9 closed on its own change; the stop domain gets the same Clock value as the scheduler; the engine set is closed for 0.5.0; run-7y72.sqlite.8 and .9 land before the gate; run-gh3i.14: accept the limit, README states it. |
| 17:05 | run-lead runs the controlled-host campaigns in one quiet window after wave-1 builds stop; the acceptance-glob fix in REQ-DBSQ-0014 and REQ-STO-0005 is accepted; the check_gate.py hostname fix goes in run-7y72.w1.7. |
| 17:50 | Approved: the transaction-handle proposal as written (REQ-STO-0003; ADR-RUN-0023 decision 14 Q2 reworded); run-gh3i.19 option 2 (cron writes are their own transactions); REQ-DBSQ-0017; the borderline Jev state (REQ-STO-0002 statement 8 counts as borderline). Check the one-Box-per-operation cost before the pins. |
| 18:00 | The lead keeps every working agent at two queued tasks until the shared assignment cron is registered for phase-g. |

## What I didn't verify

- The brief text after the last fix pass. Two review rounds ran; the fixes from the second were not reviewed again.
- Any command in a brief. No planner ran a build, a test or a sitr query.
- Line numbers in briefs carried over from round 1.
- The cron planner's classing of the Monty row-deadline reads as stop-domain reads.
- The wave grouping: I chose it and a script of mine applied it; no tool or reviewer checked it.
- The phase file checks (C1 and part of C15): there is no `.atm-bd/phase-g.toml`.

- The sc-lint counts were made with helper version 0.8.5, below the repository's 0.8.9 floor, and exclude the template. The sqlx figure is run-lead's estimate.
- That the hot-path functions hold the measured time.
- That the sitr pointer queries match: a planner read the eight SQLite ones against phase-g, but nobody ran `raptor implements validate` (bead run-7y72.sqlite.1).
- The content of the transport-dual and config-layers designs; I saw only that their design beads are closed.
- What review #249 had before it merged.
- Jev results for REQ-STO-0003, ADR-RUN-0026 and ADR-RUN-0027 are the authoring agents' runs, not re-run by the lead.
- runl's and runs' test results on their own branches are their reports until the merged wave branch is re-run.

## Appendix A: every phase-d item

Disposition is for 0.5.0. "develop" is 37a4c0b; phase-g evidence is at 4a45c0a.

### Phase-d items classified for release 0.5.0

Evidence: origin/develop 37a4c0b and origin/integrate/phase-g 4a45c0a. All storage records cited on develop (ADR-RUN-0023, ADR-RUN-0024, REQ-STO-*, REQ-DBSQ-0006..0016, REQ-DBSX-*, REQ-CRON-0022/0023, REQ-RUN-0333) have Status Proposed, so KEPT means stated, not yet Active. The PRD (v2.1) is identical on develop and phase-g.

#### Table 1: anchors

| Item | What it said | Disposition | Carried or replaced by / reason |
|---|---|---|---|
| ANC-001 | Tested registry dependency floors, CI proves low and high resolve | DROPPED | Retired v5 in phase-d; no minimal-versions recipe on develop or phase-g. |
| ANC-002 | CI installs pinned CLIs from immutable release binaries, not cargo install | DROPPED | Retired v3. Behaviour exists anyway in docs/development/ci.md (checksums.txt, no cargo install) but no record carries it. |
| ANC-003 | Template generation succeeds with sc-compose 1.8.0 | DROPPED | Locked but not carried: develop CI default compose-version is 1.7.0; no record names 1.8.0. |
| ANC-004 | Link sc-compose#1041 upstream distribution issue | DROPPED | Retired v4; no hit on develop or phase-g. |
| ANC-005 | Repository tooling declares sc-compose minimum 1.8.0 | DROPPED | Not carried: no .sc/generation-tools.json on develop or phase-g; REQ-RUN-0703 absent. |
| ANC-006 | Plan QA-1 passes and plan merges before any sprint branch | DROPPED | Retired process anchor about phase-d plan PR ordering. |
| ANC-007 | Sprint d-1 ships rusqlite >=0.41, closes #132 | DROPPED | Retired v4; sprint plan item. rusqlite 0.43 already shipped in 0.3.0 CHANGELOG. |
| ANC-008 | No sqlx 0.9 plus rusqlite 0.41 in one writer on 0.2.1 | DROPPED | Retired v3; sqlx-resolve fixture still exists on develop, ADR-RUN-0012 itself superseded by ADR-RUN-0023. |
| ANC-009 | Sprint d-1b adds minimal-versions recipe, replaces ~ and = pins | DROPPED | Retired v3; develop manifests still carry =/~ pins; no minimal-versions recipe. |
| ANC-010 | d-2 publish tail waits for d-1 and d-1b merges | DROPPED | Retired process anchor about sprint ordering. |
| ANC-011 | Sprint d-1b raises rmcp to >=3.9.0, documents RUSTSEC-2026-0462 | DROPPED | Retired v3; develop sc-command and sc-runtime still use rmcp ~3.9. |
| ANC-012 | Release crates must not depend on sc-compose or ATM crates | DROPPED | Retired v5 in phase-d (replaced by ANC-061), but REQ-RUN-0005 on develop still states the ban; see ANC-061. |
| ANC-013 | Document test-util instrument_router for consumers (#131) | DROPPED | Retired v8; shipped in 0.3.0 per CHANGELOG, no new record needed. |
| ANC-014 | Phase d planning stays on plan/phase-d with own PR | DROPPED | Retired process anchor about the phase-d branch. |
| ANC-015 | Skills enforce sc-compose minimum as lower bound | DROPPED | Not carried: REQ-RUN-0703 absent on develop and phase-g; no minimum_version lookup in change_report.py. |
| ANC-016 | Published dependency requirements allow newer SemVer-compatible releases | DROPPED | Retired v5 (see ANC-037); same intent is stated by PRD-ENG-9. |
| ANC-017 | Dependency CI tests minimum and latest of changed ranges | DROPPED | Retired v4; no minimal-versions or min/latest job on develop or phase-g. |
| ANC-018 | Advisory validation runs against consumer of released crates | DROPPED | Retired v3; no record asks for it. |
| ANC-019 | Each upper bound needs a manifest comment naming the break | DROPPED | Retired v5 (see ANC-037); no record or manifest comments on develop. |
| ANC-020 | Primary CI sc-compose install uses GitHub Release archives | DROPPED | Locked but no record; behaviour present in docs/development/ci.md and rust-build-cache action only, a CI doc not a record. |
| ANC-021 | Cron rows default to the app's SQLite database file | KEPT | REQ-RUN-0333 (daemon with cron and SQLite passes the SQLite database storage by default), REQ-CRON-0022, PRD-CRON-3; all seen on develop. |
| ANC-022 | All SQLite writes go to single writer via async channel | KEPT | REQ-DBSQ-0006 (one bounded tokio mpsc channel, capacity 256) and REQ-DBSQ-0007, docs/sc-runtime-db-sqlite/requirements.md on develop. |
| ANC-023 | Only SQLite write connection is owned by writer thread | KEPT | REQ-DBSQ-0012 (writer owns the only write-mode connection) on develop. |
| ANC-024 | Writer replies only after the transaction commits | KEPT | REQ-DBSQ-0011 (reply only after the batch's SQLite transaction commits) on develop. |
| ANC-025 | Writer commits queued writes in one transaction | KEPT | REQ-DBSQ-0009 (1 ms drain) and REQ-DBSQ-0010 (one BEGIN IMMEDIATE per batch) on develop. |
| ANC-026 | Callers must not use spawn_blocking to submit writes | KEPT | REQ-DBSQ-0007: a crate of this workspace MUST NOT call tokio::task::spawn_blocking to submit a write request. |
| ANC-027 | Async callers submit writes without blocking their thread | KEPT | REQ-DBSQ-0007 (async write awaits admission and reply, ends at deadline) on develop. |
| ANC-028 | App with SQLite has no sqlx SQLite driver in cargo tree | KEPT | REQ-RUN-0333 (generated app tree MUST NOT list sqlx-sqlite) and REQ-DBSX-0001 (adapter tree lists no sqlx-sqlite). |
| ANC-029 | Generation rejects cron with the no-database layout | KEPT | REQ-RUN-0333: 'Generation MUST reject cron together with the no-database layout.' Seen on develop. |
| ANC-030 | Cron keeps one active row per schedule name after move | KEPT | REQ-CRON-0022: rejects second active row with the name inside the insert transaction, CronError::AlreadyActive. |
| ANC-031 | Cron still refuses rows beyond the configured row limit | KEPT | REQ-CRON-0022: row over the schedule row limit rejected in the insert transaction, CronError::InvalidSpec (ADR-RUN-0014). |
| ANC-032 | SQLite, Postgres, MySQL backends all implement one Storage<T> | KEPT | REQ-STO-0001 (Storage<T> read/read_all/write) and REQ-STO-0006 (one contract, three engines), ADR-RUN-0023 decisions 1-4; status Proposed. |
| ADR-RUN-0011 | No block_on in production, except SQLite writer thread | SUPERSEDED | ADR-RUN-0023 decision 8 and REQ-DBSQ-0012 forbid block_on in the SQLite crate; ADR-RUN-0011 holds with no writer-thread exception. |
| ANC-033 | One generic atomic operation over several row operations | KEPT | REQ-STO-0003: AtomicStorage::transaction(spec, producer) commits or discards all row operations; REQ-STO-0006 requires it on all engines. |
| ANC-034 | Backend crates hold no consumer-specific type, schema or SQL | KEPT | REQ-STO-0002: sc-storage and adapter crates MUST NOT define a row type (outside tests); REQ-CRON-0022 defines CronRow in sc-cron. |
| ANC-035 | Public storage functions must not panic | KEPT | REQ-STO-0001: 'A public function of sc-storage MUST NOT panic'; REQ-STO-0004 typed StorageError. |
| ANC-036 | Writer thread panic gives waiting callers an error | KEPT | REQ-DBSQ-0012: writer panic returns StorageError DBSQ.CHANNEL_CLOSED to every awaiting caller. |
| ANC-037 | No upper version bound in published manifests | KEPT | PRD-ENG-9 (sc-runtime does not pin consumers' dependencies). Manifests still have =/~ pins and NFR-RUN-0007 still pins rmcp, so code does not yet comply. |
| ANC-038 | Record tested dependency set under .sc-runtime/ metadata | UNDETERMINED | PRD-ENG-9 only says state tested minimum versions; no .sc-runtime/ file in any record. Owner must say if the metadata file is wanted. |
| ANC-039 | sc-monty has no sc-*, tokio or serde_json dependency | KEPT | PRD-MONTY-2: sc-monty ONLY has pydantic/monty dependencies. No crate or ADR yet; PRD intent only. |
| ANC-040 | sc-monty defines no cron types or cron names | UNDETERMINED | PRD-MONTY-2 and -3 imply it but do not say it; no sc-monty crate or record. Owner decision on sc-monty in 0.5.0 settles it. |
| ANC-041 | Only sc-monty compiles or runs Monty code | KEPT | PRD-MONTY-1: one Monty implementation in sc-monty. Intent only; sc-cron still hosts Monty on develop, no sc-monty crate. |
| ANC-042 | Moving Monty hooks must keep every existing hook test | UNDETERMINED | PRD section 7 says move not rewrite (PRD-ENG-3) but no test-preservation text; no sc-monty move exists. |
| ANC-043 | Hook data goes to Monty hooks as values, not JSON strings | UNDETERMINED | develop sc-cron monty_host.rs has json_to_monty (MontyObject), but no record states it; phase-d only REQ-CRON-0001. Code intent not read in full. |
| ANC-044 | Compiled hook session saved as blob row via Storage<T> | KEPT | PRD-MONTY-5 (compiled Monty binary saved in a table belonging to sc-cron). Storage<T> detail and blob row type are not in any REQ. |
| ANC-045 | Session keyed by SHA-256 of source via sc-sha plus dump version | KEPT | PRD-MONTY-5 (SHA-256 of Monty source through sc-sha). Dump-format-version part not stated; no record beyond PRD. |
| ANC-046 | Use stored session only when key matches hook source | UNDETERMINED | Follows from PRD-MONTY-5 keying but no record states it; no blob cache code on develop. Needs owner decision whether cache ships. |
| ANC-047 | Capture compiled session blob right after compile | UNDETERMINED | Only PRD-MONTY-5 (described as designed on the fly, open to refinement); no record or code. Same owner decision as ANC-046. |
| ANC-048 | Reject schedule write whose hook source does not compile | DROPPED | No record and no code hit on develop or phase-g (HOOK_COMPILE, 'does not compile' grep empty). |
| ANC-049 | Monty command transform source replaceable without rebuild | KEPT | PRD-CMD-10 and PRD-MONTY-4 on develop. |
| ANC-050 | Docs say Transform, storage_read, storage_write are unstable | DROPPED | storage_read, storage_write and Transform do not exist on develop or phase-g; nothing to document. |
| ANC-051 | Plan and records must not forbid later transform extensions | KEPT | PRD-CMD-12 and PRD-ENG-7 on develop (nothing may rule out second input or transform inside atomic unit). |
| ANC-052 | Transform and storage_* signatures allow later extension | DROPPED | Those signatures do not exist on develop or phase-g; PRD-CMD-12 only keeps the option open, builds nothing. |
| ANC-053 | Plan names which cron commands use shared command path | DROPPED | Plan-text anchor for the phase-d plan; product intent sits in PRD-CRON-5 (cron follows command pattern). |
| ANC-054 | Sprint states reason for each cron command off shared path | DROPPED | Plan-text anchor for phase-d sprints; PRD-CRON-5 holds only the product intent. |
| ANC-055 | Consuming app can modify end-user JSON before schedule write | KEPT | PRD-CRON-6 on develop. |
| ANC-056 | Tcli convertible directly to Tsql needs no hand transform | UNDETERMINED | PRD-CMD-3/-4 define the transform but do not state the no-transform case; phase-d REQ-RUN-0201/0302 text not on develop. |
| ANC-057 | Records must not say command path must be hand-written | KEPT | PRD-CMD-11 (no requirement or ADR says the command path must be hand-written). |
| ANC-058 | Records must not forbid consumer-side code generator | KEPT | PRD-CMD-11 and PRD section 9 (code generation follow-up on the consumer side). |
| ANC-059 | Plan states which widget commands use storage_read/write | DROPPED | Plan-text anchor; storage_read/storage_write absent on develop and phase-g. |
| ANC-060 | One widget write command goes through storage_write | DROPPED | storage_write not on develop or phase-g; no current record asks for it. |
| ANC-061 | Release crates depend on no sc-compose crate except sc-sha, no ATM | UNDETERMINED | REQ-RUN-0005 (develop) states the ban with no sc-sha exception; PRD-MONTY-5 uses sc-sha. Settled when sc-sha use is decided. |
| ANC-062 | sc-monty starts as exact copy of sc-cron Monty code and tests | UNDETERMINED | No sc-monty crate or record on develop or phase-g; PRD-ENG-3 only says copy working code. Owner decision on sc-monty settles it. |
| ANC-063 | One widget read command goes through storage_read | DROPPED | storage_read not on develop or phase-g; no current record asks for it. |

#### Table 2: plan, intent and sprint deliverables

| Item | What it said | Disposition | Carried or replaced by / reason |
|---|---|---|---|
| INTENT-adoption | Unblock beads-cache SQLite upgrade; upstream migration PR open | SUPERSEDED | rusqlite 0.43 shipped in 0.3.0 (CHANGELOG); ADR-RUN-0023 consequences note beads-cache needs a schedule-row migration. Upstream PR status unknown. |
| INTENT-dependencies | Tested floors no upper bound; Cargo.lock; tested-dependencies.json | UNDETERMINED | PRD-ENG-9 carries floors/no pinning; lock and .sc-runtime json not in any record. Owner decides if they ship in 0.5.0. |
| INTENT-release | Coordinated 0.3.0 across nine crates | SUPERSEDED | 0.3.0 released 2026-11-23 with other content; 0.4.0 follows; ADR-RUN-0023 adds sc-storage and sc-runtime-db-sqlx; no sc-monty. |
| INTENT-authority | PRD v2.0 is top authority | SUPERSEDED | PRD v2.1 on develop and phase-g (identical) replaces v2.0. |
| PLAN-stub | Superseded by live beads plan | DROPPED | Stub file with no deliverable text; phase-d plan branch only. |
| d-1 (stub) | Superseded by live beads plan | DROPPED | Stub, no deliverable text. |
| d-2 (stub) | Superseded by live beads plan | DROPPED | Stub, no deliverable text. |
| d-3 release (stub) | Superseded by live beads plan | DROPPED | Stub, no deliverable text. |
| d-4 (stub) | Superseded by live beads plan | DROPPED | Stub, no deliverable text. |
| PLAN-index | Ten sprint lines d-3..d-12 with dependencies | DROPPED | Sprint ordering index for the phase-d plan; process only. |
| DOC-issue-133-sweep | Issue #133 dependency range sweep inventory | DROPPED | Retired ANC-009 sweep; no hit on develop or phase-g. |
| DOC-registry-audit | Registry documentation audit, Part of sc-runtime section | DROPPED | Audit note; no current record asks for the README section. |
| DOC-hardening-rounds | Plan hardening round log | DROPPED | Process record of a superseded plan. |
| run-d-3 | Sprint d-3 dependency-qualification, no dependencies | DROPPED | Sprint bead wrapper; ordering and branch name only. |
| d-3.1 | Changed-registry dependency sweep to >= floors, no upper bound | UNDETERMINED | PRD-ENG-9 states the intent; develop still has =/~ pins. Owner decides whether a 0.5.0 pin sweep is wanted. |
| d-3.2 | Update READMEs with API changes; keep test-util helper | SUPERSEDED | test-util instrument_router (#131) shipped in 0.3.0 CHANGELOG; READMEs follow each release. |
| d-3.3 | Own pin removal in manifests (rmcp, utoipa, daemon) | UNDETERMINED | Same decision as d-3.1: develop still has rmcp ~3.9 and utoipa =6.0.0; NFR-RUN-0007 still pins rmcp. |
| d-3.4 | One check_dependency_manifests checker with unit tests | UNDETERMINED | Checker absent on develop and phase-g; would enforce PRD-ENG-9. Settled with d-3.1 decision. |
| run-d-4 | Sprint d-4 generation-tooling, no dependencies | DROPPED | Sprint bead wrapper; ordering only. |
| d-4.1 | Declare sc-compose minimum >=1.8.0, release-archive install | DROPPED | Not carried: CI default compose-version 1.7.0; no generation-tools.json; ANC-005/020 dropped. |
| d-4.2 | SC_COMPOSE before PATH; real generation with 1.8.0 | KEPT | docs/architecture.md (driver locates sc-compose via SC_COMPOSE, then PATH), REQ-RUN-0305. The 1.8.0 part is not carried. |
| d-4.3 | change_report.py enforces sc-compose minimum | DROPPED | REQ-RUN-0703 absent on develop and phase-g. |
| run-d-5 | Sprint d-5 storage-contract | SUPERSEDED | Content now in REQ-STO-0001..0006, 0012 and ADR-RUN-0023 (docs/sc-storage/requirements.md); wrapper itself dropped. |
| d-5.1 | One sc-storage Storage<T> plus AtomicStorage::transaction(spec, producer) | KEPT | REQ-STO-0001 (Storage<T>), REQ-STO-0003 (AtomicStorage::transaction(spec, producer)), REQ-STO-0006; Proposed. |
| d-5.2 | Row descriptors, typed StorageError, widget storage extensions | KEPT | REQ-STO-0002 (StorageRow descriptor) and REQ-STO-0004 (StorageError kind/code/retryable/recovery). Widget extensions not found. |
| d-5.3 | CronRow and open CronStorage interface in sc-cron | KEPT | REQ-CRON-0022: sc-cron defines CronRow and CronStorage over Storage<CronRow>; no CronStore wrapper named. |
| d-5.4 | Register sc-storage in registries and boundaries with floors | KEPT | ADR-RUN-0023 decision 11 layer table and boundary for sc-storage (phase-g boundaries/sc-storage); floors and no-upper-bound not carried. |
| d-5.5 | Amend REQ-RUN-0002/0702, NFR-RUN-0009, DBSQ, CRON for nine crates | SUPERSEDED | ADR-RUN-0023 decisions 12-13 and activation-conflicts.md list the amendments on activation, for different crates. |
| d-5.6 | Record one-checker interim rule in ADR-RUN-0005 | DROPPED | Tied to the d-3 checker and sc-lint#936; no hit on develop or phase-g. |
| d-5.7 | Deliver sc-monty as single Monty implementation, copy first | UNDETERMINED | PRD-MONTY-1/-2 keep intent; no sc-monty crate, ADR or REQ on develop or phase-g. Owner decision settles it. |
| run-d-6 | Sprint d-6 sqlite-storage, depends on d-5 | SUPERSEDED | Replaced by ADR-RUN-0023 decision 2 and REQ-DBSQ-0006..0016 (SQLite adapter, bounded channel, batch, readers). |
| d-6.1 | SQLite implements Storage<T> and AtomicStorage::transaction | KEPT | REQ-STO-0006: sc-runtime-db-sqlite MUST implement Storage<T> for every row type and AtomicStorage. |
| d-6.2 | Transaction body non-suspension; panic and writer failure rules | SUPERSEDED | ADR-RUN-0023 Q4: body awaits are the application's concern; REQ-DBSQ-0007 reply deadline and REQ-DBSQ-0012 CHANNEL_CLOSED replace it. |
| d-6.3 | Generic backend holds no cron or application table type | KEPT | REQ-STO-0002: adapter crate MUST NOT define a row type outside its tests. |
| d-6.4 | Rusqlite >=0.41 floor; thin SQLite store over generic backend | KEPT | REQ-RUN-0333 (generated SQLite app stores through sc-runtime-db-sqlite), ADR-RUN-0024 (app owns schema). rusqlite 0.43 shipped; floor form not carried. |
| d-6.5 | Retire public raw-SQL SqliteWriter facade in 0.3.0 | SUPERSEDED | REQ-DBSQ-0014 keeps SqliteWriter execute and transaction; ADR-RUN-0023 Q5: raw query stays as known backdoor. |
| run-d-7 | Sprint d-7 postgres-storage, depends on d-5 | SUPERSEDED | Replaced by REQ-DBSX-0001..0003 and ADR-RUN-0023 decision 3 (sc-runtime-db-sqlx crate, postgres feature). |
| d-7.1 | Postgres implements Storage<T> and AtomicStorage::transaction | KEPT | REQ-STO-0006 (sc-runtime-db-sqlx implements Storage<T> and AtomicStorage on Postgres), REQ-DBSX-0001. |
| d-7.2 | Split sqlx umbrella; qualify live query macros and offline data | SUPERSEDED | ADR-RUN-0023 decision 10 and REQ-RUN-0333: compile-time query! given up; no .sqlx directory; round-trip test per row type. |
| d-7.3 | Bound serialization retries and pool waits with finite defaults | KEPT | REQ-DBSX-0002: finite pool deadline and retry defaults, serializable isolation, Conflict kind after last retry. |
| run-d-8 | Sprint d-8 mysql-storage, depends on d-5 | SUPERSEDED | Replaced by REQ-DBSX-0001..0003 and ADR-RUN-0023 decision 3 (mysql feature). |
| d-8.1 | MySQL implements Storage<T> and AtomicStorage::transaction | KEPT | REQ-STO-0006 (sc-runtime-db-sqlx on MySQL), REQ-DBSX-0001. |
| d-8.2 | Split sqlx umbrella for MySQL; live query macros | SUPERSEDED | ADR-RUN-0023 decision 10 and REQ-RUN-0333: query! given up; no .sqlx directory. |
| d-8.3 | Bound retries and pool waits for MySQL | KEPT | REQ-DBSX-0002 (finite defaults, serializable, Conflict kind). |
| run-d-9 | Sprint d-9 cron-app-storage, depends on d-5 | SUPERSEDED | Replaced by REQ-CRON-0022 (CronStorage over Storage<CronRow>) and REQ-CRON-0023 (schema spec). |
| d-9.1 | CronStore over Storage<CronRow>+Storage<MontyBlobRow>, once in sc-cron | KEPT | REQ-CRON-0022 for CronRow and CronStorage; MontyBlobRow part not carried (see ANC-044). |
| d-9.2 | Scheduler awaits app storage; hooks on sc-monty; tick, stop kept | KEPT | REQ-CRON-0022 (scheduler takes CronStorage from the embedding app; no spawn_blocking). sc-monty part not carried. |
| d-9.3 | Legacy cron.db to app DB migration, idempotent import | UNDETERMINED | ADR-RUN-0023 removes sc-cron's own database and notes beads-cache needs a row migration; no REQ for an import. Owner decides. |
| d-9.4 | Port async CronStorage conformance suite; retire legacy DB | KEPT | ADR-RUN-0023 decision 11 (CronStorage integration tests per adapter) and REQ-CRON-0022 (no rusqlite in sc-cron). |
| d-9.5 | Compile hook on submit; persist session blob in MontyBlobRow | UNDETERMINED | Only PRD-MONTY-5; no record or code for compile-on-submit or blob table. Same owner decision as ANC-046..048. |
| d-9.6 | Replace sc-cron's Monty code with calls to sc-monty | UNDETERMINED | No sc-monty crate or record; develop sc-cron still depends on monty directly. Owner decision on sc-monty. |
| run-d-10 | Sprint d-10 shared-service-transforms | DROPPED | Sprint wrapper; storage_read/write combinators absent and no record asks for them. |
| d-10.1 | Generated service uses Storage<Tsql>; storage_read/write combinators | DROPPED | storage_read and storage_write absent on develop and phase-g; REQ-RUN-0333 covers adapters only. |
| d-10.2 | Python/Monty transform caller calling sc-monty directly | UNDETERMINED | PRD-CMD-5 and PRD-CMD-10 want Monty/Python transforms; nothing built or recorded. Owner decides scope. |
| d-10.3 | Document sc-command helpers; widget backend calls use Storage | DROPPED | No WidgetStore/Storage helper text on develop or phase-g; nothing asks for it. |
| d-10.4 | Route widget create/delete/get via storage_write/read | DROPPED | storage_read/storage_write absent; anchors ANC-060/063 not carried. |
| d-10.5 | Document Transform/storage_* as provisional in 0.3.0 | DROPPED | Those items do not exist; 0.3.0 shipped without them. |
| run-d-11 | Sprint d-11 generated-app-composition | SUPERSEDED | Intent carried by REQ-RUN-0333 (generated apps use published adapters, register schema specs); wrapper dropped. |
| d-11.1 | Wire generated service/storage/cron; SQLite cron rows in one file | KEPT | REQ-RUN-0333: SQLite app passes its database storage to cron by default; server engine by sqlx feature. |
| d-11.2 | Reject db=none+cron; migrate legacy cron file only if given | KEPT | REQ-RUN-0333 rejects cron with no-database layout. Legacy-file migration not carried (see d-9.3). |
| d-11.3 | Exercise real CLI/HTTP/MCP paths with Monty transforms | DROPPED | storage_read/write and Monty transforms not on develop or phase-g; no record asks. |
| d-11.4 | Run d-3 manifest checker on generated outputs | UNDETERMINED | Same decision as d-3.4: checker would enforce PRD-ENG-9; not built. |
| run-d-12 | Sprint d-12 beads-cache-and-release | DROPPED | Sprint wrapper; release content replaced by 0.3.0/0.4.0 actuals. |
| d-12.1 | Migrate beads-cache to published storage and cron 0.3.0 | UNDETERMINED | Outside repo; ADR-RUN-0023 lists beads-cache migration as a consequence only. Owner decides whether it is a 0.5.0 deliverable. |
| d-12.2 | Publish nine-crate coordinated 0.3.0, sc-storage first | SUPERSEDED | 0.3.0 released 2026-11-23 with different content; 0.5.0 adds sc-storage and sc-runtime-db-sqlx per ADR-RUN-0023. |
| d-12.3 | Update README, release notes, benchmark evidence for release | SUPERSEDED | Replaced by CHANGELOG 0.3.0 and 0.4.0 entries; NFR-DBSQ-0001/NFR-DBSX-0001 own benchmark reports. |
| d-12.4 | Remove rmcp =3.8.0 pin in cron-consumer test manifest | DROPPED | Tied to retired ANC-011; develop still pins rmcp ~3.9. |
| d-12.5 | Reuse manifest checker on archives and registry validation | UNDETERMINED | Same decision as d-3.4. |
| d-12.6 | Generate tested_dependencies recommendation and .sc-runtime files | UNDETERMINED | Same as ANC-038: absent on develop and phase-g; PRD-ENG-9 only states tested minimums. |

#### Table 3a: on phase-d, not on phase-g

| Item | What it said | Disposition | Carried or replaced by / reason |
|---|---|---|---|
| ADR-RUN-0020 | Shared typed storage and atomic operations | SUPERSEDED | ADR-RUN-0023 (Storage<T>, AtomicStorage, StorageRow, StorageError, SQLite writer, sqlx adapter, cron as consumer) and ADR-RUN-0024. PRD section 9 still cites ADR-RUN-0020. |
| ADR-RUN-0021 | Shared command transforms; one Monty implementation | UNDETERMINED | No counterpart ADR on develop or phase-g; PRD-CMD-*/PRD-MONTY-* hold intent only. Owner decision on transforms and sc-monty settles it. |
| REQ-RUN-0703 | Skills accept sc-compose versions at or above declared minimum | DROPPED | Absent on develop and phase-g; ANC-015 not carried. |

#### Table 3b: status differs (only rows where an obligation differs)

| Item | What it said | Disposition | Carried or replaced by / reason |
|---|---|---|---|
| REQ-RUN-0308 | Generated store-sqlite crate (Superseded on phase-d) | SUPERSEDED | REQ-RUN-0333 and ADR-RUN-0023 decisions 10, 12: generated stores use the published adapters; activation-conflicts.md lists REQ-RUN-0308 for edit. |
| REQ-DBSQ-0005 | No runtime or template edge (Superseded on phase-d) | SUPERSEDED | activation-conflicts.md lists it for edit; REQ-RUN-0333 has generated apps use the crate. sc-runtime edge stays forbidden (ADR-RUN-0023 decision 11). |

#### Table 3c: title differs (only rows where an obligation differs)

| Item | What it said | Disposition | Carried or replaced by / reason |
|---|---|---|---|
| ADR-RUN-0012 | Dedicated SQLite writer batching | SUPERSEDED | ADR-RUN-0023 header 'Supersedes: ADR-RUN-0012' and decision 12 (in full); writer design now REQ-DBSQ-0006..0013. |
| REQ-CRON-0004 | Application schedule storage and compiled-session cache | SUPERSEDED | Schedule storage: REQ-CRON-0022 and REQ-CRON-0023. Compiled-session cache not carried (see ANC-044..047). |
| REQ-RUN-0702 | Coordinated public release of nine crates, registry consumers | SUPERSEDED | 0.3.0 released 2026-11-23 differently; nine-crate set replaced by ADR-RUN-0023 crates (sc-storage, sc-runtime-db-sqlx added). |

#### Table 3d: Phase D keywords (only rows where an obligation differs; ADR-RUN-0012, REQ-CRON-0004, REQ-RUN-0702 are in 3c)

| Item | What it said | Disposition | Carried or replaced by / reason |
|---|---|---|---|
| ADR-RUN-0011 | Amended: writer thread block_on exception | SUPERSEDED | ADR-RUN-0023 decision 8: ADR-RUN-0011 holds without exception; REQ-DBSQ-0012 forbids block_on in sc-runtime-db-sqlite. |
| ADR-RUN-0013 | sc-cron amended to Storage<CronRow>, PRD-CRON | SUPERSEDED | ADR-RUN-0023 decisions 5 and 12 supersede three sentences; REQ-CRON-0022/0023 and ADR-RUN-0024 carry the rest. |
| ADR-RUN-0014 | Row limit through CronStorage | KEPT | REQ-CRON-0022: row over the schedule row limit rejected inside the insert transaction (cites ADR-RUN-0014). |
| ADR-RUN-0018 | Cooperative cron re-planned on Storage<CronRow> | KEPT | REQ-CRON-0020/-0021 unchanged on develop; ADR-RUN-0023 decision 14 Q2 revisits bounded read via REQ-STO-0012. |
| REQ-RUN-0001 | Workspace members amended for PRD-STO | SUPERSEDED | ADR-RUN-0023 decisions 1, 3, 11 name new members sc-storage and sc-runtime-db-sqlx; REQ-RUN-0001 edit is an activation task. |
| REQ-RUN-0002 | Phase D nine-crate public package set, 0.3.0 | SUPERSEDED | ADR-RUN-0023 decision 11 crate table (no sc-monty); 0.3.0 shipped otherwise per CHANGELOG. |
| REQ-RUN-0005 | Boundary edges: sc-cron drops rusqlite, uses Storage<CronRow> | KEPT | ADR-RUN-0023 decision 11 edge table and REQ-CRON-0022 (sc-cron tree has no rusqlite or adapter crates). |
| REQ-RUN-0201 | Command paths hand-written; direct Tcli to Tsql | UNDETERMINED | PRD-CMD-3/-4/-11 give related intent; direct-conversion rule not stated on develop (see ANC-056). |
| REQ-RUN-0302 | Widget example interim; target Storage<Tsql> transform | UNDETERMINED | PRD section 9 calls hand-written commands interim; develop widget text not read against storage_read/write. Activation-conflicts lists the migrations edit. |
| REQ-RUN-0309 | sc-observability-types >=1.5.0, no upper bound | UNDETERMINED | PRD-ENG-9 and PRD section 10 row 3 name REQ-RUN-0309 for correction; develop pin form not checked. |
| REQ-RUN-0326 | Database layouts; cron needs a database; Storage<T> per store | KEPT | REQ-RUN-0333 (cron with no-database rejected; SQLite default for cron) and REQ-STO-0006; activation-conflicts lists REQ-RUN-0326 for edit. |
| REQ-RUN-0328 | Paired stores share one Storage<T> trait | KEPT | REQ-STO-0006 (one storage contract for SQLite, Postgres, MySQL) and ADR-RUN-0023 decision 4. |
| NFR-RUN-0002 | Storage calls async; no sync-over-async | KEPT | REQ-DBSQ-0007 (async write awaits, no spawn_blocking) and REQ-CRON-0022 (no spawn_blocking for CronStorage); PRD-ENG-1/-2. |
| NFR-RUN-0003 | No command path must be hand-written; no generator built | KEPT | PRD-CMD-11 and PRD section 10 row 1 (NFR-RUN-0003 named for correction). |
| NFR-RUN-0007 | rmcp pin replaced by tested floor (ANC-037/038) | UNDETERMINED | Develop NFR-RUN-0007 (Active) still says rmcp is pinned to a minor version, against PRD-ENG-9. Owner must say which governs. |
| NFR-RUN-0009 | Typed errors and no panics for nine crates incl. sc-storage | KEPT | REQ-STO-0004 and REQ-STO-0001 (sc-storage public functions MUST NOT panic); sc-monty part not carried. |
| NFR-CRON-0001 | rusqlite leaves cron's allowed list; sc-storage dependency | KEPT | REQ-CRON-0022: cargo tree of sc-cron MUST NOT list rusqlite; ADR-RUN-0023 decision 11 gives sc-cron the sc-storage edge. |
| REQ-CRON-0001 | sc-cron consumes sc-monty; no direct monty dependency | UNDETERMINED | No sc-monty crate; develop sc-cron depends on monty directly. PRD section 10 row 4 flags this record. Owner decision on sc-monty. |
| REQ-CRON-0003 | Monty hook; JSON-to-value; storage_read/write hooks | UNDETERMINED | No sc-monty or storage_read/write on develop; hook obligations unchanged in the develop text I read. |
| REQ-CRON-0020 | Cron operations re-planned over Storage<CronRow> | KEPT | REQ-CRON-0020 on develop plus REQ-CRON-0022; bounded schedule query tied to REQ-STO-0012. |
| REQ-DBSQ-0002 | Public SQLite surface becomes async Storage<T> implementation | SUPERSEDED | REQ-DBSQ-0014 (blocking feature keeps SqliteWriter) and REQ-STO-0006 replace the four-item public list. |
| REQ-RT-0003 | Stores opaque; Storage<T> home undecided | UNDETERMINED | ADR-RUN-0023 decision 11 puts sc-storage in layer 0 but does not say if sc-runtime's Stores type changes. |

#### Table 4: crates and directories

| Item | What it said | Disposition | Carried or replaced by / reason |
|---|---|---|---|
| (none) | No phase-d-only crate or source directory | KEPT | All crates exist on develop (sc-command, sc-config, sc-cron, sc-cron-commands, sc-runtime, sc-runtime-db-sqlite, sc-transport, sc-config-py). |
| docs/plans/phase-d | Plan, anchors, anchor runs, Jev runs directory | DROPPED | Plan branch artefacts; process only. |
| sc-storage (planned) | New std-only crate exposing async Storage<T> | KEPT | ADR-RUN-0023 decision 1, REQ-STO-0006 (no rusqlite, sqlx-core or workspace edge). Dir is on phase-g; not under crates/ on develop (37a4c0b). |
| sc-monty (planned) | Ninth public crate: single Monty implementation | UNDETERMINED | No crate, ADR or REQ on develop or phase-g; PRD-MONTY-1/-2 only. Owner decision settles it. |
| sc-config-py | phase-g-only Python bindings crate (reverse direction) | DROPPED | Not a phase-d item; already on develop (crates/sc-config-py), shipped in 0.4.0 notes. |
| phase-g-only dirs | Reverse-direction list of phase-g directories | DROPPED | Not a phase-d item; no phase-d obligation to classify. |
| sc-runtime-db-sqlite | Planned as published SQLite Storage<T> backend (d-6) | KEPT | ADR-RUN-0023 decision 2 and REQ-STO-0006; crate retained (exception X1). |
| sc-runtime-db-sqlx | Records exist on develop only; no crate directory | SUPERSEDED | ADR-RUN-0023 decision 3 and REQ-DBSX-0001 replace phase-d's template-resident Postgres/MySQL engines. |

Rows 3b, 3c and 3d not listed are status-only or scope-note differences (for example REQ-RUN-0313..0325, ADR-RUN-0305/0307, ADR-CRNC-0001, REQ-CRNC-0002); no phase-d obligation was found that the newer text lacks, but most of those were not opened (see Checked by hand).

#### Counts

- Table 1: anchors: KEPT 26, SUPERSEDED 1, DROPPED 28, UNDETERMINED 9 (rows 64)
- Table 2: plan, intent and sprint deliverables: KEPT 17, SUPERSEDED 17, DROPPED 22, UNDETERMINED 13 (rows 69)
- Table 3a: on phase-d, not on phase-g: KEPT 0, SUPERSEDED 1, DROPPED 1, UNDETERMINED 1 (rows 3)
- Table 3b: status differs (only rows where an obligation differs): KEPT 0, SUPERSEDED 2, DROPPED 0, UNDETERMINED 0 (rows 2)
- Table 3c: title differs (only rows where an obligation differs): KEPT 0, SUPERSEDED 3, DROPPED 0, UNDETERMINED 0 (rows 3)
- Table 3d: Phase D keywords (only rows where an obligation differs; ADR-RUN-0012, REQ-CRON-0004, REQ-RUN-0702 are in 3c): KEPT 10, SUPERSEDED 5, DROPPED 0, UNDETERMINED 7 (rows 22)
- Table 4: crates and directories: KEPT 3, SUPERSEDED 1, DROPPED 3, UNDETERMINED 1 (rows 8)

#### Checked by hand

Carrying record text opened with git show/grep on origin/develop: ANC-021..036 (REQ-DBSQ-0006..0014, REQ-STO-0001..0004/0006/0012, REQ-DBSX-0001/0002, REQ-CRON-0022, REQ-RUN-0333, ADR-RUN-0023); ADR-RUN-0011 (develop text plus ADR-RUN-0023 decision 8); ANC-012 and ANC-061 (REQ-RUN-0005); ANC-037/016 (PRD-ENG-9, repo guidelines, NFR-RUN-0007, develop manifests); ANC-038, 044..052, 055..058 and PRD items (PRD sections 3-9 read); ANC-020, 002, 003 (docs/development/ci.md, action.yml); ANC-043 (monty_host.rs only); d-4.2 (docs/architecture.md driver text); d-5.1..d-8.3, d-9.1, d-9.2, d-9.4, d-11.1, d-11.2 (same develop records); 3a, 3b, 3c and 3d rows (phase-d record bodies grepped for keyword lines; develop side read only for the records named).

Classified from the inventory notes alone, without opening a carrying record: ANC-001, 004..011, 013, 014, 017..019 (retired, evidence is the inventory's 'retired' flag); ANC-005, 015, 053, 054, 059, 060, 063; ANC-062, 039..042 beyond PRD wording; all run-d-N wrapper rows, PLAN-*, DOC-*, stubs, INTENT-* rows, d-3.*, d-4.1, d-4.3, d-5.5..d-5.7, d-9.3, d-9.5, d-9.6, d-10.*, d-11.3, d-11.4, d-12.*; Table 4 rows other than sc-storage and sc-runtime-db-sqlx.

Not opened in 3d (assumed scope-note only, from the inventory keyword flag): ADR-RUN-0001, 0016, 0019, 0203, 0305, 0307; NFR-CRON-0002, NFR-RT-0001; REQ-CRNC-0002, REQ-CRON-0019, REQ-RUN-0301, 0313..0325, 0327, 0332. Only REQ-RUN-0313 was read ('deferred and does not apply to Phase D').
