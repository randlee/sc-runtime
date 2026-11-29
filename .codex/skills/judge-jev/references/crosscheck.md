---
name: crosscheck
version: 0.10.0
description: Compare one record with whole records or individual statements.
---

# Crosscheck records

Use `crosscheck` when writing or changing a record to find overlap or restrictions
against existing records (ADR-JEV-0010, REQ-JEV-0218/0219/0220). It reports
probabilities; the consumer decides which pairs need review and the owner resolves
them. It does not edit records or choose which record wins.

```bash
uv run --script "$J" crosscheck --req REQ-EX-0001 --against REQ-EX-0002 \
  --against ADR-EX-0001 --split --index index.json --dry-run
uv run --script "$J" crosscheck --req REQ-EX-0001 --against REQ-EX-0002.s4 \
  --index index.json --project <project> --run-name comparison-1
```

Choose exactly one A with `--req`, `--adr`, or `--nfr`. Repeat `--against ID`
for whole Bs, or use `--against-all` for every index record except A. A selected
record with Raptor diagnostics is refused before any send.

`--split` expands whole REQ/NFR Bs into all their statements, including MUST,
MUST NOT, SHOULD and MAY; ADR Bs stay whole. `ID.s<i>` selects any statement
without `--split`, using its original 1-based position in the index's statements
list. Duplicate selections are compared once. With `--against-all --split`,
REQ/NFR records without statements are skipped and listed in `data.skipped`.
Explicitly selecting an empty record returns `RECORD.STATEMENTS`.

Per-statement comparison is the sensitive mode. Calibration on sc-agent located a
restriction with probability 0.53 before a fix and 0.02 after it; whole-record
comparison diluted that signal. Consumers choose thresholds: the calibration
suggests about 0.4 for a conflict review flag, rather than the quality gate's 0.6.
These are model probabilities, not measured correctness or a built-in threshold.

## Requests and size

A's text appears once in `state.a: {id, text}`. Each B appears in the instructions
of `b<i>_restates` (yes/no) and `b<i>_relation` (unrelated / compatible /
A restricts B / B restricts A / both). REQ/NFR text includes both
`requirement_statement.text` and every statement as a `- ` line; ADR text is its
decision text. A statement B carries that statement plus its own record's
Definitions paragraph in both question instructions. The entry's `statement`
field keeps the original statement text. Shared definitions files are not yet
carried by crosscheck (issue #160).

`--per-request` defaults to 8 Bs. Requests are packed in selection order until
that limit or `--max-request-bytes` (default 24000) would be exceeded. The byte
count uses the same JSON serialization sent to the client, including Unicode
escapes. A single B that does not fit with A is `JEV.CONTEXT_EXCEEDED`, exit 2;
text is never truncated. Every request is packed before the first send.

`--dry-run` prints `data.pairs`, `data.requests`, and `data.request_bodies` and
makes no client, credential, consent or log calls. It can reveal input text.

`--questions FILE` replaces the shipped `assets/questions/crosscheck.json`.
Keep its schema/version and the `restates` and `relation` question names and
choice names. Change their instructions and criterion descriptions as needed.
Both instructions must contain `{id}` and `{text}`; these placeholders are
replaced with B's identifier and text. `doctor FILE` validates the template.

## Results and offline fixtures

The JSON envelope is `{success, data, error}`. A successful run has `data.entries`,
one per pair: `item` (A id), `partner` (B record id), `statement_index` and
`statement` (both null for a whole B), `overlap_p` (P(yes) to restates), and
`relation` (the probability of each of the five choices). Entries have no class.
`data.pairs` and `data.requests` are counts; `data.model` names the answering
model when all responses name the same one, and `data.models` lists all names.

Live calls use judge-jev's default model and need `--project` or `SC_PROJECT`
(sc-agent owns configuration resolution) and the user's remote-judge consent.
The first missing-project or provider refusal stops the run with exit 2 and
the actual error. Commands do not automatically retry. Ctrl-C during a send
stops later packs and exits 130 with `CANCELED`.

`--answers-file FILE` runs offline without a project or remote consent. Fixture
keys are `<A>/pack-<n>/r1`, `<A>/pack-<n>`, `pack-<n>`, or `*`; pack numbers
start at 1. Values are the usual answer maps for that pack's `b<i>_restates` and
`b<i>_relation` questions, including choice, confidence, and every probability.
The model is reported as `fixture`. Run logs use `--run-name` and the existing
judge-jev logger. Log lines follow `jev-batch-result/1`, including its threshold
metadata; crosscheck does not apply that threshold to pair results. Keep live
results outside the repository.
