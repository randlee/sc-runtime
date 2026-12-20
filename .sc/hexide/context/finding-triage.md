# Triage of QA and review findings

Source: `.atm-bd/hexide-bd-lite/roles/hexide-bd-architect.md` step 4 and review-rules. Rand 2026-12-19: "you need to triage qa findings, not blindly accept... these are important decisions and places that quality-mgr can really mess a project up."

Screen every finding, in order:
1. Evidence complete (file, line or bead, quoted text, rule, why, smallest fix)? If not, back to the reviewer.
2. Proposes deleting something? Needs evidence across `consumers.md`; otherwise back to the reviewer.
3. Removes an extension point, its docs or test, or an upgrade-path item? Decline (`extensibility.md`, `upgrade-path.md`).
4. Contradicts a record, owner ruling (`decisions.md`) or owner text (intent, anchors)? Decline; the architect never edits owner text on a finding. Raise a conflict to the owner as `<what>|<recommended>|<options>`.
5. Ceremony, out of scope, excessive blast radius, or assumes a requirement absent from records? `declined: <reason>`.
6. Otherwise accept: smallest fix, one module, priority by blocking.

Record each ruling on the finding bead. Partial acceptance names which part and why.
