# Phase H decision log

Every decision taken in phase H after the plan was locked: what was decided, who decided it, why, and the intent or plan line it follows. Bead ids hold the full evidence.

## Process rules (owner)

| What | Who | Why | Aligns with |
| --- | --- | --- | --- |
| Triage accepts only real defects, net-negative removals, and what an Active record or PRD line requires; everything else is declined with a reason. | Rand, 07:45, 7 Dec | Earlier triage let near-total finding counts through as work. | CLAUDE.md "Honest Work, No Ceremony" |
| Triage creates fixes; several findings may share one fix bead (at most one per module); a finding closes when its fix is accepted. | Rand, 07:47, 7 Dec | One fix per finding multiplied beads and builds. | hexide-bd triage step |
| One build pass at the wave head, not one per fix. | Rand, 7 Dec | Per-fix builds stalled wave 3 for hours. | hexide-bd `--lite` |
| The final wave review runs `--conservative`; the other waves run aggressive. | Rand | Late waves should not attract new scope. | plan.toml review `ceiling` |
| Publication is promised generated capability; keeping the reader metrics API is the reversible default; a Proposed record status needs no new implementation. | Rand, via apyr 01M98R821AY72KK69W59D1FTV9 | Close owner questions without parking work. | intent.md (generated workspace uses the new crates) |
| A missing or misaligned record never blocks: fix it in the same or the records PR, log it here, continue. Escalate only publication, user-visible names, or contradictions of intent or plan. | Rand, 11:17 PT 7 Dec, via arch-ai 01M98Z0KZWWHKRZ38FMKQB9XYH | Execute to close. | intent.md |

## Planning-time owner decisions

| Bead | What | Who | Why | Aligns with |
| --- | --- | --- | --- | --- |
| run-phase-h.1 | Per-crate line limits = optimal + 15% headroom, rounded up to 10. | Rand 14:40 | Freeze budgets before work. | plan.toml `reduce` targets |
| run-phase-h.2 | sc-runtime-db-sqlite limit 4080 (measured +875 vs planned +150). | Rand 14:40 | Same headroom rule applied to the measured adapter. | plan.toml budgets |
| run-phase-h.3 | The sc-lint record directive (H5) is added to sc-lint-attributes now as a no-op stub (sc-lint PR #998). | Rand 14:49 | Records need an attribute before sc-lint analyses it. | anchor H5 |
| run-phase-h.8 | Superseded legacy records that do not parse are deleted (option A): REQ-CRON-0002/0003/0019, NFR-CRON-0002, ADR-RUN-0018/0019, and by the same rule REQ-CRNC-0001/0002, NFR-CRNC-0001; references repointed. | Rand 14:40 | They cannot be judged or traced. | intent.md (no new records beyond the PRD) |
| run-qg3t.6 → sc-storage-sqlx module | A shared sqlx Postgres/MySQL adapter crate replaces the ad-hoc bead. | Rand, 7 Dec | One adapter for both remote engines. | sc-cron-split PRD |

## Wave rulings

| Bead | What | Who | Why | Aligns with |
| --- | --- | --- | --- | --- |
| run-3f8d.12 | LIKE is ASCII case-insensitive in every adapter; non-ASCII folding is outside the contract. | Rand 00:42 (01M97TP7FC2252RVFT7XXWC26D) | One portable rule over three engines. | REQ-STO-0103 (amended, PR #316) |
| run-3f8d.45, .38 | Template stores: option (b), no move of read/write rows into schema. | arch-ai 01M9815X | The move grew the postgres-only and mysql-only layouts by ~+29 lines. | line budgets, plan.toml |
| run-faw6.9 | Scheduler failures are one error event each, not run events. | pyr under arch-ai authority | Run events describe runs. | REQ-CRON-0110 (amended aa07b3c, #316) |
| run-faw6.12 | Bounded drain grace on shutdown; Monty cannot be interrupted. | pyr under arch-ai authority | An unbounded join can hang shutdown. | REQ-CRON-0111 (amended f38e16f, #316) |
| run-faw6.11 | `EngineStore::open` keeps the storage classification through `StoreError::from`. | pyr | Callers see one error type. | template store contract |
| run-faw6.13 | No ADR-RUN-0011 amendment; point 6 already permits the same-line allow. | pyr under arch-ai 01M989K30TMXXK6RY9SEKNTGMV | The record already covers it. | ADR-RUN-0011 |
| run-faw6.15 | Generated cron stays SQLite-only. | pyr, from intent | Daemon changes beyond wiring are out of scope. | intent.md out-of-scope |
| ADR-RUN-0012/0301/0015 | Amendments for the benchmark contract and gate (records PR #316). | Rand ruling 01M97TJQCKV601SASE7P4MJYT1 | Records followed the delivered benchmark. | ADR-RUN-0015 |
| run-faw6.8 | Reader-lane metrics API kept. | Rand (reversible default) | Removal is reversible later. | requirements.md:43 |
| run-faw6.14 → run-phase-h.11.2 | sc-invoke, monty-invoke and sc-cron become publishable and enter the release manifest (orders 8–10). Publication itself stays Rand's. | Rand (publication is promised capability) | The generated workspace pulls them from crates.io. | template/workspace.template.toml:24-26 |
| run-qg3t f10 | REQ-DBSQ-0021/0022, REQ-DBSX-0001/0002 stay Proposed; no implementation. | Rand | Status is not a work item. | plan-anchor guidelines |
| run-phase-h.11.1 | Format the benchmark scripts (no ruff exclusion); the FAIL page states the failure; accepted evidence at 95e7857 stays. A fresh campaign under a new tag is a release-time question. | arch-ai 18:01Z under Rand 17:19Z | Excluding scripts weakens a gate. | ADR-RUN-0015 |
| run-phase-h.11.4 | Copy-check pins follow the `blocking` → `sync` feature rename. | pyr; verified by runs | Only the cfg token changed; bodies identical. | qualified-copy contract |
| run-phase-h.10 | H5 attributes implemented; executable coverage unmet until sc-lint releases the directive; not a phase blocker. | apyr/runs audit 01M98RKWF1W6ZV9692W6PA7QT6 | Upstream PR #998 is parsing only. | anchor H5 |
| run-phase-h.11.6 | Record attributes use a private `sc_record` alias of `sc_lint` so released sc-lint 0.8.9 parses the crate. | Rand 11:09 PT via arch-ai | Released tooling must pass. | anchor H5 |
| run-phase-h.11.7 | monty-invoke and sc-cron inherit authors/edition; internal path deps state version "0.5.0". | Rand 11:09 PT via arch-ai | sc-lint SCB-MANIFEST-001/002. | workspace manifest policy |
| run-phase-h.11.5 | The 10 SCB-CYCLE-003 findings are a linter false positive (single-owner StorageRow/UpstreamValidation self-loops); path-scoped exclusion over 6 files with a deletion condition. | pyr for arch-ai 01M98YJJYX5SE13MC42JYWQSY7 | sc-lint ignores the same shape for From/Clone but the list is not configurable; SCB-CYCLE-001 still guards real cycles. | sc-lint.toml analyser policy |
| run-phase-h.11.8 | Supply chain: update serde_json (RUSTSEC-2026-0649/0650); ignore unmaintained atomic-polyfill (via pinned monty 1.6.0, no safe upgrade); allow CDLA-Permissive-2.0 (webpki-roots via sqlx); allow the sc-lint git source until #998 is released. | pyr | `just lint` runs cargo deny/audit, which the sc-lint failure had hidden. | deny.toml policy, run-phase-h.10 |

## Still owner-only

- Publishing to crates.io (sc-invoke, monty-invoke, sc-cron; and any crate with the sc-lint git dependency).
- The sc-lint release carrying the record directive (run-phase-h.10).
- Whether a fresh benchmark campaign under a new tag is needed before release.
- run-faw6.8: reader metrics kept by reversible default; removal remains Rand's call.
