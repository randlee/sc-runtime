# Phase n: architect final review (hex-arch-1)

Pinned head: integrate/phase-n a62613d5fed75a745f7d76704330f1e928aca570 (base 1edfd737).

Verdict: pass, with one minor fix (run-phase-n.65, P3, non-blocking).

## Checked at the pinned head
| Record | Result |
|---|---|
| REQ-RUN-0304 v1.3.0 / D50 | 7 Liquid conditional lines in template .rs (limit: under 10), all at permitted locations: daemon lib.rs `pub mod ai;` and its extensions() call, CLI lib.rs `mod ai;` and its extend line, api-types `pub mod ai;`, plus the mcp and mcp_app lines. No Liquid varies a body. |
| REQ-RUN-0716/0717 | No shared (non-ignored) .rs file names sc_ai; every AI file is in the `ai == false` ignore list (22 paths). |
| REQ-RUN-0720/0725 | DoctorConfig (doctor.skip_checks) is shared, in lib.rs, and feeds composition for every project. |
| REQ-RUN-0721 / D6 | env_sources.rs (DirectoryCache) registers on the cron Invokers (cron.rs:107) and the AI host. |
| REQ-RUN-0727 / D51, REQ-RUN-0356 | Generic extension list (daemon and CLI); selected_database() accessor; both in docs/upgrade/phase-n.md. |
| D17 F9 / .40 | ai_origin.rs: Origin is checked against the runtime allow-list; the empty-list case rejects any browser Origin, with a test (ai_acceptance.rs:173). |
| D52 | sc_ai::describe shares register's bind list (crates/sc-ai/src/ops/register.rs:97). |
| ADR-RUN-0011 | No sleep in the generated CLI. |

## Findings
| finding | call | fix bead | reason |
|---|---|---|---|
| FR-1 | fix | run-phase-n.65 | template/cargo-generate.toml:57: ai_store/<layout>.rs files are ignored only when ai=false, so an ai=true project ships four unused layouts (REQ-RUN-0304: whole-file variants via conditional ignore) |

No open reviewer or QA finding beads remain for phase n.

## Carried to phase o
- run-40ra (P1): Envelope<Vec<T>> schema components collide. When fixed, delete the AiProfiles and cron-list workarounds and reclaim the sc-ai lines.
- Phase-end simplify: sc-ai is 2961 (D52.4); check whether rustfmt can keep the bind! list compact. panel.ts is 825 lines.

## Removal accounting (phase-wide)
| crate | estimated | landed | kept | obsolete | pending |
|---|---|---|---|---|---|
| sc-cron | 14 | 0 | 14 | 0 | 0 |

## Not verified
CI on a62613d was still running at review time (just lint/test, fixture generations). I did not run the generation suite; this review reads source at the pinned head.
