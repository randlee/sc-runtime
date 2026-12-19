## REQ-RUN-0702: Release `v0.1.0`: crates published, repository tagged

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

The release `v0.1.0` of the repository `randlee/sc-runtime` is complete only
when all of the following hold.

1. The four workspace crates `sc-config`, `sc-transport`, `sc-command` and
   `sc-runtime` MUST each be published to crates.io. `sc-runtime` depends on
   the other three, so it MUST be published after them.
2. Every `Cargo.toml` under `template/` that names one of the four crates
   MUST name it by a crates.io version requirement that the published version
   satisfies. At the tagged commit the template MUST NOT contain a `path =`
   or `git =` dependency on any of the four crates and MUST NOT contain a
   `[patch.crates-io]` entry for any of them.
3. The template CI fixture matrix, which generates, lints and tests one
   project per file in `wizard/fixtures/*.json` and is owned by
   [REQ-RUN-0701](requirements.md), MUST be green at the tagged commit. This
   item adds one thing to it: in this run the generated projects MUST resolve
   the four crates from crates.io, not from the checkout.
4. The commit that satisfies points 2 and 3 MUST carry the git tag `v0.1.0`.
5. `examples/spike`, the throwaway spike that proved the stack before the
   crates existed, MUST be absent at the tagged commit. The obligation to
   delete it is owned by [REQ-RUN-0103](requirements.md); this point and
   criterion 5 only check the result at the tag.

The version number of each published crate is not constrained by this
requirement; each crate carries its own version.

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
It MUST remove both development packages and every facade/adapter path/rewrite,
use the command-owned canonical port and private generated adapter, prove the
exact registry 1.5.0 logger/types pair, and retain real admission/saturation/
disconnection, unwind mapping, lifecycle and best-effort proof. The guards MUST enforce this exact profile and reject the former
development/future-upstream split; never bypass them. Full logger/OTLP and sc-compose/ATM SDK exclusions remain mandatory.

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
The exact commit published and proven MUST be tagged `v0.1.1`; no source or
manifest change may intervene between the five publications, registry-only
generated proof and tag. That explicit proof runs only **after** all five
publications/index availability with `scripts/new_project.py --release`, no
checkout paths/git/patches, and cron/Monty build/tests. Preserve the qualified
kit/preflight, no-edits fixture generation, controlled-host benchmarks and
isolated lifecycle requirements. This plan grants no publication or tag action
and records no QA/proof pass.

### Rationale

A generated project must depend on the four crates by crates.io version
([REQ-RUN-0003](requirements.md)), because a path dependency copied into each
project can never be upgraded. Until the crates are published that rule can
only be met through a patch entry or a git tag standing in. The release is
the point at which generated projects become upgradeable by a normal
`cargo update`.

### Success Criteria

1. `cargo info sc-config`, `cargo info sc-transport`, `cargo info sc-command`
   and `cargo info sc-runtime` each report a version published on crates.io.
2. `git tag -l v0.1.0` prints `v0.1.0`.
3. At the tagged commit, `grep -rn "path *=\|git *=\|patch.crates-io"
   template --include='Cargo.toml*'` prints no line that refers to
   `sc-config`, `sc-transport`, `sc-command` or `sc-runtime`.
4. The fixture-matrix workflow run for the tagged commit is green, and the
   `Cargo.lock` of a project generated in that run lists the four crates with
   source `registry+https://github.com/rust-lang/crates.io-index`.
5. `git ls-tree -d v0.1.0 examples/spike` prints nothing.
6. For the `0.1.1` continuation, later release epic `run-h0h` records the
   five `0.1.1` crates published in the order above, records
   `sc-runtime-db-sqlite` as unpublished, and proves a release-mode generated
   workspace resolves those five packages from crates.io without checkout
   patch/path/git overrides. Its evidence includes the initial 1.5.0 bridge
   profile, development package removal, real admission/unwind/lifecycle proof,
   updated strict guards and human-authorization predicates above. Future
   upstream direct Arc cleanup is tracked separately. b-18 supplies the
   required phase implementation, qualified kit/install, and source-contract
   evidence; it does not supply or waive this later release evidence.
7. At `run-h0h` release acceptance, `git tag -l v0.1.1` prints `v0.1.1`, the
   tag resolves to the exact commit recorded by that epic's publication
   evidence, and the registry-only generated proof was run against that same
   source commit without an intervening source or manifest change. Phase B
   readiness reports the outstanding release conditions rather than claiming
   criteria 6–7 passed.


Phase C authorized 0.2.0 continuation

The owner clarified on 2026-11-04: "I expect we will release all crates every
release". C-4 is the sole authorized release handoff for all six public crates
at the shared 0.2.0 version: sc-config, sc-transport, sc-command, sc-runtime,
sc-cron and sc-cron-commands. The internal publish=false SQLite helper stays
private. Publish in dependency order, including command before cron/runtime
and cron before adapter, after each prerequisite's exact registry visibility.
The tag v0.2.0 identifies that shared-version release only after the existing
human authorization and real consumer-proof conditions hold.

C-3 owns coherent normal manifests/lock/template and canonical kit-input
regeneration; C-4 qualifies the existing pinned kit's all-crates version
checks, ordered publication and exact registry visibility. It then runs the
no-patch registry fixture. Checkout-patched tests cannot establish registry
acceptance. ADR-RUN-0203 retains the frozen third-party package/schema matrix
and rusqlite0.39/libsqlite3-sys0.37 constraint. Historical selective-probe
failure is not a current capability prerequisite; do not claim it passed or
add an unnecessary selective publisher enhancement. No hand-edited vendored
workflow bypass or publication authority follows from these declarations.

---
