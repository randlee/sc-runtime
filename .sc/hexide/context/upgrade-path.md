# Upgrade path

Authority: charter rule 3 ("Preserve upgrade paths"), `docs/architecture.md` (upgradeability; public recipes `setup`, `lint`, `test`, `upgrade`; consumer-owned recipes survive repeated `sc-lint init`).

- Published crates: semver; a breaking change needs an ADR amendment and Rand's approval of the API snapshot change; release notes (`docs/releases/<version>.md`) list every removed or changed item with the consumer's migration step.
- Template: generated code is not upgraded in place. Every template change that a consumer of the previous version would need to apply by hand is listed in the release notes with the exact edit, so an existing project can follow it. Keep logic in crates so most improvements arrive by `cargo update`.
- npm `sc-runtime-ui`: exact pins in the template; version moves with the release.
- Byte-identity: every previous-version fixture keeps generating identical output unless the release notes say why (phase-j J7 done-when).

Review consequence: a change that moves logic from a crate into the template, or that changes a template contract without a release-note migration step, breaks the upgrade path.
