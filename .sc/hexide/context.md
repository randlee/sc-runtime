# sc-runtime Hexide context (router)

Read first: hexide reviewers, architects, planners and quality-mgr. This file says what correct is here and routes to one file per topic. Exceptions are in `exception.yaml`. Normative force lives in the records cited; these files summarise and point, they do not add requirements.

**What this repository is.** A multi-consumer scaffolding framework: published crates (one per layer) plus a `cargo-generate` template rendered into each consumer project, an npm package for UIs, and generation tooling. Not an application. Source: `docs/framework-charter.md`.

**The product promise (Rand, 19 Dec 2026).** A consumer gets complete scaffolding out of the box, clear documentation of every extension point, and a clear upgrade path when sc-runtime is upgraded. A finding, fix or plan that weakens any of the three is wrong here, however small it makes the diff.

| Topic | File | Read when |
|---|---|---|
| Consumers and what exists for them | [context/consumers.md](context/consumers.md) | before proposing any deletion (review-rules: deletion needs evidence across these consumers) |
| Layers, crates and edges | [context/layers.md](context/layers.md) | any change to a crate's public API, dependencies or responsibilities |
| Extensibility guidelines | [context/extensibility.md](context/extensibility.md) | any plan, finding or code touching public APIs, the template or generation contracts |
| Upgrade path | [context/upgrade-path.md](context/upgrade-path.md) | any change to a published crate, the template, or the npm package |
| Significant decisions | [context/decisions.md](context/decisions.md) | before reopening something; check here and the cited source first |
| Triage of QA and review findings | [context/finding-triage.md](context/finding-triage.md) | architect and planner, every QA or ceremony round |

Owner: the architect (pyr@run) keeps these files current; changes in meaning need an owner decision recorded in `decisions.md`.
