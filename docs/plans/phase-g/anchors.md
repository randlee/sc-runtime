# Anchors - phase-g

Constraints captured during planning. Each anchor is a testable statement written by the orchestrator and approved by the user; the user's verbatim words are kept beneath it as provenance. Every anchor is judged at the planning gate and again at the development gate. Edit `anchors.json`, not this file; this file is rendered.

Intent: `docs/plans/phase-g/intent.md`

| ID | Status | Summary | Stated |
| --- | --- | --- | --- |
| ANC-001 | proposed | Copy first | 2026-12-03T23:02 |
| ANC-002 | proposed | Only proven improvements | 2026-12-03T23:00 |

## ANC-001

Anchor: When a working implementation of a deliverable exists in atm-core, another repository or an earlier phase, the first commit of that deliverable MUST copy that implementation, changing only what is specific to the source's domain and what compilation requires.

> I always say copy and only make changes that are proven to improve.

Said by Rand, relayed by arch-ai to the phase-g lead after wave 1 grew production code 17,321 -> 21,742, 2026-12-03T23:02. Status: proposed. Version 1.

Summary: Copy first

Scope: a bead adds or replaces storage, writer, reader-pool, scheduler-store or adapter code; a bead names atm-core or an earlier phase as its reference

Deterministic check to pair with the development gate: diff each copied file against its source at the named revision; every differing line appears in the commit message's deviation table

## ANC-002

Anchor: A change to copied code MUST NOT land unless its bead records the proof that it improves the copy: a benchmark result, a fixed defect, or fewer production lines with the same behaviour.

> Idk why we didn't start with exact copy of atm-core SQLite and only allow improvements

Said by Rand, same conversation, 2026-12-03T23:00. Status: proposed. Version 1.

Summary: Only proven improvements

Scope: a bead changes a file that was copied from a reference implementation

Deterministic check to pair with the development gate: the bead's notes name the benchmark run, the failing-then-passing test, or the sc-lint production line counts before and after
