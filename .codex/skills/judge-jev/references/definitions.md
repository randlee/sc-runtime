---
name: definitions
version: 0.10.0
description: The one place that says how definitions work in judge-jev - where a term is defined, how to look one up, add one and test one, and what a request carries.
---

# Definitions

Jev's `term` question asks whether every term in a statement is "common usage, defined in this record, or defined in a linked record". Jev sees only the record and the definitions its request carries, so a term defined anywhere else is undefined to Jev.

## Where a term is defined

| The term is used by | Define it in |
| --- | --- |
| more than one record (a shared term) | the repository's definitions file, `.sc/judge-jev/definitions.ttl`, and nowhere else |
| this record only | the record's own `Definitions:` paragraph, the first paragraph under `### Requirement Statement` (create it if absent) |
| everyone, in its plain meaning | nowhere: it is common usage |

A shared term is defined exactly once, in a definitions file: `definitions.ttl` or `<name>.definitions.ttl` in `.sc/judge-jev/`.

## Look a term up

1. Search the definitions file: `grep -n 'jj:term "<term>"' .sc/judge-jev/definitions.ttl`.
2. Search the records' `Definitions:` paragraphs: `grep -rn '<term>' docs/` (or the record roots in `.raptor/sources.toml`).
3. If a record's paragraph already defines a term another record now uses, the term is shared: add it to the definitions file (next section) and attach every record that uses it, the original one included. Then remove it from the original record's paragraph only if that record is not accepted (not in `.sc/judge-jev/accepted.jsonl`); an accepted record is frozen, so leave its paragraph until it is next reworked, then re-verify and re-freeze it.

Reuse the existing wording; never write a second definition of a term.

## Add a term

Shared term: add one `jj:Definition` to `.sc/judge-jev/definitions.ttl`, with one `jj:Attachment` per record that uses it. The record IRI is `<repository URN>#<record id>` (the index's `metadata.repository`):

```turtle
@prefix jj: <urn:judge-jev:ontology#> .
@prefix d:  <urn:judge-jev:definition:> .
@prefix a:  <urn:judge-jev:attachment:> .

d:fast a jj:Definition ; jj:term "fast" ; jj:text "Finishes within 5 s on the reference host." ;
    jj:source "docs/requirements/perf.md" ; jj:attachedTo a:fast-1, a:fast-2 .
a:fast-1 a jj:Attachment ; jj:record <urn:raptor:repo:example#REQ-ABC-0001> .
a:fast-2 a jj:Attachment ; jj:record <urn:raptor:repo:example#REQ-ABC-0002> .
```

An attachment with `jj:location` reaches only requests made at that location. A definition reaches a record's requests only through an attachment: a record that uses the term but has no attachment is judged without it.

Then run `doctor --index <index>`. `DEFINITION.REPOSITORY_UNKNOWN` means the index has no `metadata.repository`, so every record IRI is `urn:raptor:repo:unknown#<id>` and no attachment matches: fix the Raptor inventory first. `DEFINITION.RECORD_UNKNOWN` on a new record clears once the index includes it.

Authors working in parallel who attach to the same definition edit the same `jj:attachedTo` line: expect a merge conflict and merge those branches one at a time.

Record-only term: one sentence in the record's `Definitions:` paragraph, built from facts already in the record or the repository.

In both cases nothing is invented: take the meaning from the repository and cite its file and line in your report, never in the record.

## Test a term

```bash
uv run -q --script "$J" doctor --index index.json
uv run -q --script "$J" compare-definition --req REQ-ABC-0001 --index index.json --definition urn:judge-jev:definition:fast
```

- `doctor` checks every tree and definitions file and calls nothing (no Jev, no key). Errors, exit 2: an unloadable or invalid file, a definition IRI in two files. Warnings, exit 0: `DEFINITION.REPOSITORY_UNKNOWN`, `DEFINITION.UNATTACHED`, `DEFINITION.RECORD_UNKNOWN` (with `--index`), `DEFINITION.LOCATION_MISSING`, `DEFINITION.SOURCE_MISSING`.
- `compare-definition (--req|--adr|--nfr <id>) --index <file> --definition <iri>... [--location <loc>] [--threshold <p>]` judges the record without and with the candidates (the record's other definitions are in both arms) and reports each answer on both sides. `data.threshold` and the `compare` log event record the threshold applied. Arms are logged as `<run>.without` and `<run>.with`; `--dry-run` shows both requests. `--answers-file` keys `with/<record>/<node>`, `without/<record>/<node>` (or `with/*`, `without/*`) belong to one arm and win over the shared `<record>/<node>`, `<node>` and `*`.
- Keep a definition only when `data.material` is `true`: an answer's choice flips, or its confidence crosses the threshold (default 0.6, at or above decides). Moving between failing choices, or from 0.90 to 0.95, is not material. Jev is noisy below 0.5: confirm a material result with a second comparison. Remove a definition that changes nothing.
- A candidate no request reaches is `DEFINITIONS.NOT_ATTACHED`; an unknown IRI is `DEFINITIONS.NOT_FOUND`.

A record-only term is tested by judging the record (`quality`): its `term` answer is the test.

## What a request carries

A definition is data in the request state, never in a question (ADR-JEV-0008): `state.definitions` is `[{term, text}]` sorted by term, and `state.location` names the location of a request made at one. `quality` and `compare-definition` take `--definitions <file>` (repeatable; default every `definitions.ttl` and `*.definitions.ttl` in `<--repository-root>/.sc/judge-jev/`).

- A definition attached to a record alone is in every request about that record; one attached to a record and a location only in a request at that location. A request no definition reaches is byte-identical to one without the feature.
- Definitions are never truncated and count toward `--max-request-bytes` and the log-event size check, before any call.
- Each file is Turtle checked by `assets/shapes/definitions.shacl.ttl` and loaded as its own named graph, so a tree's digest does not change.
- A bad file is `INPUT.MISSING`, `INPUT.MALFORMED` or `DEFINITIONS.INVALID` (over 128 KiB, a blank-node definition, a literal record, an attachment with two records, an over-long or multi-line term, an absolute or `..` path, a definition IRI in two files), never a crash.
- Every request, answer, result, wave and verdict event carries `definitions: [{iri, term, digest}]`; the digest is the SHA-256 of term, text and source.
