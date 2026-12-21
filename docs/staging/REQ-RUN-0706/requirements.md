## REQ-RUN-0706: Release `0.1.1`: initial five-package release on the 1.5.0 shim profile

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** Rand Lee  

### Requirement Statement

Split from [REQ-RUN-0702](../REQ-RUN-0702/requirements.md) on 2026-12-20 (decision run-phase-j.275): the `0.1.1` continuation.

Phase B's `0.1.1` continuation is also binding under this requirement. Its
human-authorized crates.io order is `sc-config` (1), `sc-transport` (2),
`sc-command` (3), `sc-runtime` (4), then `sc-cron` (5). All five publish at
`0.1.1`; `sc-runtime-db-sqlite` remains unpublished. Generated manifests use
normal crates.io version requirements satisfied by `0.1.1`, and the
release-mode generated lockfile proves registry resolution with no checkout
path, git dependency, or `[patch.crates-io]` override.

Timing amendment — 2026-10-30: the owner directed that matching upstream
`1.5.1` publication follows Phase B. Sprint b-13 establishes the `0.1.1`
contract without publication. Sprint b-18 owns the Phase B integration
acceptance root: real development composition using the approved registry
`1.5.0` logger through the unpublished development adapter, shared logger
ownership, HTTP+cron JSONL, shutdown precedence, real isolated GitHub-hosted
SIGINT/SIGTERM lifecycle proof, qualified exact-kit installation with complete
package-safe destination inventory, repeat dry-run/drift proof, and
pre-publication source/preflight contracts. REQ-RUN-0701's fixture matrix and
b-18's no-edits generation sequence remain phase acceptance gates. This
amendment does not accept b-18 or Phase B as complete.

Initial release amendment — 2026-10-31: Release epic `run-h0h` owns the
initial five-package 0.1.1 release with the actual registry 1.5.0 shim profile
in [ADR-RUN-0017](architecture.md#adr-run-0017-initial-release-observability-shim).
Its obligations are the statements below; never bypass the guards. The 1.5.0 shim profile is: both development packages and every facade/adapter path/rewrite removed, the command-owned canonical port and private generated adapter used, the exact registry 1.5.0 logger/types pair proven, and real admission/saturation/disconnection, unwind mapping, lifecycle and best-effort proof retained. Full logger/OTLP and sc-compose/ATM SDK exclusions remain mandatory.

Matching published 1.5.1, upstream trait/direct Arc proof and restoration of
cron's command prohibition are a separate future cleanup task, outside this
initial release epic. At release readiness refresh registry discovery; an
indeterminate result fails closed. Actual publication plus capability, not a
version string, triggers cleanup as specified by ADR-RUN-0017. Published but
incompatible capability blocks release for remediation; working capability
prevents a further shim release until cleanup. Human authorization and
credentials remain required for publication in the five-package order above.

Before any upload, run one verified multi-package Cargo dry run selecting all
five packages together and inspect normalized `.crate` manifests/contents.
The exact commit published and proven carries the tag `v0.1.1` (statement below); no source or
manifest change may intervene between the five publications, registry-only
generated proof and tag. That explicit proof runs only **after** all five
publications/index availability with `scripts/new_project.py --release`, no
checkout paths/git/patches, and cron/Monty build/tests. Preserve the qualified
kit/preflight, no-edits fixture generation, controlled-host benchmarks and
isolated lifecycle requirements. This plan grants no publication or tag action
and records no QA/proof pass.

**MUST statements:**

- Release epic `run-h0h` MUST ship the 1.5.0 shim profile.
- The release guards MUST reject every profile other than the 1.5.0 shim profile, including the former development/future-upstream split.
- The exact commit published and proven MUST be tagged `v0.1.1`.

### Rationale

The `0.1.1` release publishes the five packages on the registry 1.5.0 shim profile of [ADR-RUN-0017](../../architecture.md#adr-run-0017-initial-release-observability-shim), from one proven commit.

### Success Criteria

1. For the `0.1.1` continuation, later release epic `run-h0h` records the
   five `0.1.1` crates published in the order above, records
   `sc-runtime-db-sqlite` as unpublished, and proves a release-mode generated
   workspace resolves those five packages from crates.io without checkout
   patch/path/git overrides. Its evidence includes the initial 1.5.0 bridge
   profile, development package removal, real admission/unwind/lifecycle proof,
   updated strict guards and human-authorization predicates above. Future
   upstream direct Arc cleanup is tracked separately. b-18 supplies the
   required phase implementation, qualified kit/install, and source-contract
   evidence; it does not supply or waive this later release evidence.
2. At `run-h0h` release acceptance, `git tag -l v0.1.1` prints `v0.1.1`, the
   tag resolves to the exact commit recorded by that epic's publication
   evidence, and the registry-only generated proof was run against that same
   source commit without an intervening source or manifest change. Phase B
   readiness reports the outstanding release conditions rather than claiming
   criteria 6–7 passed.

### Related Documents

- [REQ-RUN-0702](../REQ-RUN-0702/requirements.md): the `v0.1.0` release this record is split from.

---
