# Phase J findings audit
Pinned: wave/phase-j-12 @ 43165ed60f140dc000eb65cf77432a6c1b4c6782 (ancestor of integrate/phase-j @ 433346dd3b972f1bb847e4b0fbe2ede021b564b5)
Inventory: 260 findings (`bd list --all -l phase-j -l stage:finding -n 0`): 257 closed, 3 open (.307 .308 .309, filed by the phase review).

Closed, with fix SHA: 125 SHAs cited; 112 are ancestors of the pinned head (landed yes).
Closed, delegated to another bead: 77 resolved to a landed SHA by chain; 26 are plan or record text fixes with no SHA, not individually re-verified (.13-.39 plan fixes landed via plan PR #448 before the base; .66/.67 via .115/.116).
Closed, rejected (duplicate/declined/decided): 29, reasons accepted as recorded.

Fix not landed at the pinned head (unresolved):
- run-phase-j.269 .274 .275 .277 .278 .279 .282 .300 | 6aff460, 77cdc13 | landed no (records PR #485 still OPEN; .289 also depends on #485)
- run-phase-j.242 .248 .256 .265 | 50ed03e c1a1719 4edb7c8 8dfe194 | landed no (records PRs #472/#474/#478/#481 merged to develop only; not in the phase branch)
- run-phase-j.262 | 3b3be7e | landed no (only on feature/phase-j-parity-node-exec; parity.rs node() at head still only filters is_file)
- run-phase-j.165 | f4d9725 | landed no (only on records/adr-cmd-0001-exact-keys; not merged)
- run-phase-j.307 .308 .309 | open, new this phase end
