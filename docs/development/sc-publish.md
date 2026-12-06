# sc-publish (GitHub + crates.io)

Phase A core release (**sprint a-7**) uses the **vendored [sc-publish](https://github.com/randlee/sc-publish) kit** for:

- **GitHub Releases** (tag, release gate, immutable assets)
- **crates.io** publication of `sc-config`, `sc-transport`, `sc-command`, and
  `sc-runtime` in dependency order

Hand-editing installed kit files (workflows under `.github/workflows/`,
`.github/scripts/release_*.py`, publisher agents) is not supported. Change
`release/sc-publish-consumer-input.json` or advance the kit pin, then re-run
`install.py`.

## Consumer files (this repo)

| File | Role |
| --- | --- |
| `release/sc-publish-pin.toml` | Exact upstream kit SHA |
| `release/sc-publish-consumer-input.json` | Crates, project metadata, release targets |
| `release/publish-artifacts.toml` | Rendered by install (do not hand-edit) |
| `release/publish-channel-contracts.toml` | Rendered by install (do not hand-edit) |
| `release/publish-preflight.toml` | Rendered by install (do not hand-edit) |

Phase A uses **crates + GitHub release only** (`channels: {}` in consumer
input). Homebrew, npm, PyPI, scoop, and winget are out of scope until added
to the consumer input and re-installed.

**Original Phase B hold (b-1 through b-12):** `integrate/phase-b` does not retag `v0.1.0`, does not publish,
and keeps `sc-cron` and `sc-runtime-db-sqlite` out of the consumer input
(`publish = false` on those crates). Merge to `develop` does not trigger a
crates.io release of the new workspace members.

`release_binaries` is empty: sc-runtime ships no release binaries. Per
[ADR-RUN-0002](../architecture.md) point 9, the source archive of each GitHub
Release is the one GitHub generates automatically for the tag. The release toolchain is Rust `1.98.1`, the same
`rust-version` as the workspace. Publish order is `sc-config`,
`sc-transport`, `sc-command`, then `sc-runtime`.

## Phase B continuation and later release

The owner directed on 2026-10-30 that Phase B finish before observability
`1.5.1`. b-18 prepares the `0.1.1` consumer input/order and release/preflight
source contracts, installs a qualified exact kit revision, and proves complete
output ownership plus repeat dry-run/drift. It also delivers the real development
composition, shared logger, HTTP+cron JSONL, shutdown precedence, and isolated-CI
signal lifecycle using the approved real registry `1.5.0` adapter.

The former inventory-unsafe kit pin was rejected because its actual installer destination
inventory included `docs/sprints/**`. Phase B qualified exact
revision `b6947ab2e495398a58123c60c0b86b5421f89979`, from upstream
[PR 138](https://github.com/randlee/sc-publish/pull/138). It extends the previously
qualified PR 137 revision `9677ab083e7dd3feb258235a342e321ca1b45d8d` with only
the shared release workflow and its existing regression test file. Its 85
installer destinations were unchanged. SDK-only releases stage assets outside
tracked `release/`, tolerate absent downloads, and emit a nonempty comment-only
checksum manifest with zero hash entries when no archives exist; a
retry with `already_published_channels=crates_io` preserves completed crates
publication. These behaviors come from the pinned installer output. The update from qualified
`77ae845f6b1819bca163a7629ca5598e7d40718f` changes only the empty-archive
checksum branch and its API minimum-size regression assertion: GitHub rejects
zero-byte release assets.
Qualification must enumerate every actual
copy/render/package destination, reject that class plus traversal, absolute or
duplicate paths and unsafe symlinks, and compare the inventory with real install
outputs. Upstream source history may remain in `docs/sprints/**`; checking source
checkout absence is not sufficient or required. Install from the exact qualified remote full SHA. Kit
preparation may proceed independently of runtime parents; final composition
consumes their approved merges. b-18's [validation recipe](../plans/phase-b/sprint-b-18-template-observability-integration.md#required-validation)
is authoritative for that install and inventory check.

The 2026-10-31 [initial release amendment](../plans/phase-b/initial-release-observability-shim.md)
and [ADR-RUN-0017](../architecture.md#adr-run-0017-initial-release-observability-shim)
replace the old unpublished-1.5.1 initial release prerequisite. `run-h0h`
prepares the same five 0.1.1 packages using actual registry logger/types
`=1.5.0`, the command-owned neutral contract and private generated adapter.
Delete local development packages/paths and obsolete generation-mode rewrites
before publication; the source profile is implemented and under verification.
Strict guards must enforce this exact profile, all-five normal/build identity
closures and capability-gated cleanup. Full logger/OTLP and sc-compose/ATM SDK
exclusions remain. No extra crate is published.

Before any upload, select all five interdependent packages in one verified dry
run and inspect actual `.crate` normalized manifests/contents for registry
requirements and absence of local shim/adapter/path/git/patch leakage:

```sh
cargo +1.98.1 publish --dry-run --locked -p sc-config -p sc-transport -p sc-command -p sc-runtime -p sc-cron
```

Record source/toolchain identities, archive checksums and verification output.
Do not use `--no-verify` or list-only output as build proof. Keep the actual kit
publication order config, transport, command, runtime, cron; db-sqlite remains
unpublished. Credentials, human publication authorization, qualified kit and
controlled-host benchmarks remain required. No upload or dispatch is authorized
by this documentation change. Same-source publication, registry-generated proof
and tag `v0.1.1` remain binding.

[Issue 97](https://github.com/randlee/sc-runtime/issues/97) tracks upstream cleanup
outside the initial release epic. Refresh registry availability independently
of the pinned lock at readiness; indeterminate discovery fails closed. Actual
published matching upstream trait/Noop/error and direct Arc capability proof
requires removal of the contract/adapter/pins and restoration of cron's original
forbidden command edge before another shim release. Published incompatibility
blocks release for remediation. Do not treat version >=1.5.1 as sufficient or
promise nominal trait compatibility across old/new SDK selections. The plan
requires representative current-consumer and upstream probes and an explicit
migration version strategy.

Pre-publication consumer preflight runs static release source contracts and
its active dependency guard. It cannot execute the registry-only generated
proof before all eight Rust crate publications are complete. The qualified
kit has no consumer command hook after the crate-publication stage. The later `run-h0h`
release owner must run the explicit proof after all eight Rust crate publications and
before accepting the same-source release/tag evidence:

```sh
SC_RUNTIME_REGISTRY_PROOF=1 python3 -m unittest tests.integration.generation.test_observability.GeneratedObservabilityIntegration.test_release_mode_uses_registry
```

Ordinary pre-publication discovery skips that unavailable proof. The opted-in
proof must actually execute and fail on unmet release prerequisites; it may
never report a skipped test as registry evidence.

The consumer source-contract check uses `scripts/check_release_contract_sources.sh`
to create a temporary virtual environment, install the existing generation pin
from `requirements-generation.txt` (`jsonschema==4.26.0`), and run the contract
test with that interpreter. Its Python runner reuses the command-ownership
helper with 120-second venv, 300-second pip, and 120-second test deadlines.
Cancellation unwinds owned child trees before removing the environment,
including on failure. This supplies nested generation checks on ephemeral hosted runners.
Workspace membership lists all nine crates explicitly so the qualified kit's
literal manifest validator retains the seven public crates and the unpublished
SQLite and sc-config-py crates.

The benchmark release preflight invokes `scripts/benchmark/check_release_evidence.py` for committed Monty and SQLite reports. Use a merge commit when promoting a prerelease branch so its tag remains ancestral; squashing breaks that ancestry. The release version must match the newest ancestral prerelease; an applicable ancestral prerelease tag must precede the measured and release commits; evidence must be committed after it. Material Rust, build and benchmark inputs must match, while publishing and workflow-only changes and lockstep version-only bumps do not invalidate evidence. When a later prerelease changes only those inputs, a report after an earlier ancestral prerelease may remain applicable.

A developer runs both existing campaigns on `atmbench@rand-m5` from clean, pushed
source, submits their JSON/HTML, SQLite raw samples and regenerated indexes under
`site/reports/benchmark-monty/` and `site/reports/benchmark-sqlite/`, and quality
manager reviews the committed results. The workstation can invoke the optional
Monty remote helper `scripts/benchmark/run_remote_gate.py` using its existing
SSH connection; hosted workflows never need Tailscale or SSH access to the
benchmark host. Follow
[benchmark-run](../../.claude/skills/benchmark-run/SKILL.md) for production,
review, and publication of every measured campaign, including failures.

The preflight evidence script checks committed canonical reports and raw data, controlled host and toolchain, complete cases, baselines, prerelease-tag ancestry and material input equivalence. Non-material publishing or workflow changes can follow measurement. The public QA report records independent review and the measured build; the verifier checks evidence consistency, not its authorship.

The initial release measures the workspace build, without requiring an
installed prerelease archive or already-published SDK. Registry-only consumer
proof runs after publication as described above. Existing numeric baselines
are all null: complete evidence has status `MEASURED`, not proof of ratified
performance ceilings.

## Install (a-7 or release maintainer)

```bash
# Fetch exactly the qualified consumer pin into a fresh isolated cache.
# Verify the pinned revision and inventory before installation.
SC_PUBLISH_REPOSITORY="$(sed -n 's/^repository = "\([^" ]*\)"/\1/p' release/sc-publish-pin.toml)"
SC_PUBLISH_REVISION="$(sed -n 's/^revision = "\([0-9a-f]*\)"/\1/p' release/sc-publish-pin.toml)"
test -n "$SC_PUBLISH_REPOSITORY"
test "${#SC_PUBLISH_REVISION}" -eq 40
test "$SC_PUBLISH_REVISION" != "16457e06ade6c0b003ff75addb7d694e9da41fe2"
mkdir -p .sc-publish-kit
git -C .sc-publish-kit init
git -C .sc-publish-kit remote add origin "$SC_PUBLISH_REPOSITORY"
git -C .sc-publish-kit fetch --depth 1 origin "$SC_PUBLISH_REVISION"
git -C .sc-publish-kit checkout --detach FETCH_HEAD
test "$(git -C .sc-publish-kit rev-parse HEAD)" = "$SC_PUBLISH_REVISION"
python3 -m unittest tests.integration.generation.test_observability.GeneratedObservabilityIntegration.test_pinned_publish_kit_inventory

python3 .sc-publish-kit/plugins/sc-publish/.github/scripts/bootstrap_sc_compose.py --venv .sc-publish-venv
.sc-publish-venv/bin/python .sc-publish-kit/plugins/sc-publish/install.py \
  --input release/sc-publish-consumer-input.json .
.sc-publish-venv/bin/python .sc-publish-kit/plugins/sc-publish/install.py \
  --dry-run --input release/sc-publish-consumer-input.json .
```

Add `.sc-publish-kit/` and `.sc-publish-venv/` to local gitignore habits; kit
docs recommend gitignoring the kit cache.

## Cursor vs ATM

After install, the later authorized release uses **`/cursor-publish`** (foreground session,
`.cursor/agents/publisher.md`) when working in Cursor, or the ATM publisher
teammate when using codex-orchestration. Both read the same manifests.

Human release authorization still applies for production `release.yml` dispatch
and crates.io credentials in GitHub environments.


## Phase C all-crates 0.2.0 handoff

The owner requires all public workspace crates on every release. Phase C uses
one shared0.2.0 for sc-config, sc-transport, sc-command, sc-runtime, sc-cron and
sc-cron-commands; the SQLite helper remains publish=false. The existing canonical
consumer input orders those six packages, with command before cron/runtime and
cron before cron-commands. C3 initially regenerated release metadata with the
qualified b6947ab kit pin. C4 adopts merged
[sc-publish PR163](https://github.com/randlee/sc-publish/pull/163), exact revision
`1a494e7adb067d93c57807f443ac136a8775c7d8`, through its canonical installer.
All six caller-owned crate declarations set `verify_registry_visibility=true`;
normal and retry publication stop unless an uploaded predecessor's exact version
is positively visible. The 89 unique installer destinations are verified against
that source and repeat dry-run is clean. The reviewed old-pin delta also updates
the shared sc-lint default to the existing 0.8.4 pin, validates declared preflight
checks and preserves deterministic empty-asset staging. There is no
selective-publishing-kit prerequisite.
C4 owns publication and the registry-only generated consumer acceptance after
all six exact versions are visible. The earlier Phase B five-package statements
above are historical release context and do not define current Phase C input.

## Storage foundation publication

The 0.4.0 inventory holds sc-storage for 0.5.0 (arch-ai approved): it is
absent from the consumer input, carries `publish = false` in its Cargo.toml, and
no published 0.4.0 crate depends on it. It is not listed as `publish=false`
because the pinned kit's `list-publish-plan` emits every listed crate. The six
original packages publish in order (sc-config, sc-transport, sc-command,
sc-runtime, sc-cron, sc-cron-commands) and verify registry visibility. The
SQLite helper also remained unpublished in 0.4.0. The `publish-list` preflight
check (the kit's opt-in `check_publish_plan.py`) fails when the manifest publish
list differs from the publishable crates and maturin projects.
The 0.5.0 prep lifts that hold and makes `sc-storage` and
`sc-runtime-db-sqlite` publishable in positions 5 and 6, before `sc-cron` and
`sc-cron-commands`. The Phase C handoff above records the earlier six-package
release.

## Kit revision

The current pin is `280dd370c9bf24cc3e88c167618eb2d347ba3061`, with 108
installer destinations. The earlier 0.4.0 pin was
`b8cd818cf03c5c23da671b42d20cbdfbf0647185`, which included
[sc-publish#221](https://github.com/randlee/sc-publish/pull/221) (dynamic Python
version), [#222](https://github.com/randlee/sc-publish/pull/222) (the release tag
is created after the builds, only at the built commit) and
[#224](https://github.com/randlee/sc-publish/pull/224) (publish-list check). It
had 106 installer destinations.


The sc-publish prerelease wrapper requires explicit operator authorization before it creates a tag. The consumer tagger pushes its branch and tag atomically.
