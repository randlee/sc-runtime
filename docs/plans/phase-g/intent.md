# phase-g intent (sc-runtime 0.5.0)

Status: draft for owner approval. No dev bead is dispatched until Rand approves the plan.

Phase epic: `run-7y72`. Integration branch: `integrate/phase-g`. Plan branch: `plan/phase-g` (PR #253, third layer of stack #252). Plan: [sc-runtime-0.5.0-plan.md](sc-runtime-0.5.0-plan.md).

## Owner's words

Rand, 2026-12-03, to pyr:

> the 'big' integration task we need to do is integrating the atm sqlite writer and verifying performance and incorporating the 'hot-path' protections so it is low churn once we prove it works.

> make sure all integrate/phase-f work (beads) that is not completed is migrated to phase-g bd epic.

> use priority p1-p4 ranking to prioritize work and create minimum # of edges for dependencies between crates.

> any phase-g planning should be in a new /sc-gh-stack on top of 243/248

> you can have agents pour beads for phase-g (and move any fixes/hexide improvements to phase-g bd).

> hexide-swarm is still in progress. the hexide repo describes the architecture/design patterns. this is the important info for you.

Rand via arch-ai, 2026-12-03 12:36 PT (planning brief), exit criteria for 0.5.0:

> SQLite writer at atm-core parity (benchmark gate); sc-cron on sc-storage; hexide waves to the size target; records Raptor-clean and judge-jev-passing; hot paths pinned.

Standing rule (global CLAUDE.md): "Flaky tests are prohibited by design. Any flaky test identified (one that relies on a race, timing, sleeps, event-loop ordering or load) must be re-designed to be deterministic by driving the logic with controlled inputs."

## Intent

1. Integrate the SQLite writer taken from atm-core, prove it matches or beats atm-core on the benchmark gate, then mark its hot paths so they change only to improve the benchmark.
2. Move sc-cron onto the shared storage contract (`sc-storage`), so it holds no SQLite code of its own.
3. Add the sqlx PostgreSQL and MySQL adapters on the same contract.
4. Finish what phase-f left open: the three approved wave-3 features and the remaining timing work.
5. Run hexide review waves until the case-study signal says stop, reporting size against the wave-0 baseline.

## Out of scope

Moving atm-core or sc-agent onto `sc-storage`. Storage extension beyond what sc-cron needs. Anything on `integrate/phase-f`, which is the 0.4.0 release line.

## Anchor candidates

Not locked and not screened. Only Rand locks an anchor. Each is one statement taken from the words above.

| Candidate | Statement | From |
|---|---|---|
| A | The SQLite writer's p50 write and read throughput on the controlled host MUST be at least atm-core's in the same campaign. | "verifying performance"; brief: "at atm-core parity (benchmark gate)" |
| B | Each function on the measured SQLite writer and reader path MUST carry a hot-path marker naming its NFR once the benchmark gate has passed. | "incorporating the 'hot-path' protections so it is low churn once we prove it works" |
| C | A change to a marked hot-path function MUST come with a benchmark run that shows no regression. | same; ruling Q18+Q27 |
| D | `sc-cron` MUST read and write schedule rows only through the `sc-storage` contract. | brief: "sc-cron on sc-storage" |
| E | Every record that 0.5.0 changes or pins MUST import into Raptor with no issue and pass judge-jev. | brief: "records Raptor-clean and judge-jev-passing" |
| F | Every phase-g work bead MUST have a priority from P1 to P4, and a dependency edge between two crates only where one bead needs an item the other writes. | "use priority p1-p4 ranking ... minimum # of edges" |

Candidate E narrows the brief's wording to the records 0.5.0 touches. That narrowing is question Q6 in the plan and is Rand's to decide.
