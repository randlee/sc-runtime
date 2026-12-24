## REQ-RUN-0704: Release `v0.1.0`: template manifests name the crates by published version

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** Rand Lee  

### Requirement Statement

Split from [REQ-RUN-0702](../REQ-RUN-0702/requirements.md) item 2 on 2026-12-20 (decision run-phase-j.275). The four crates are `sc-config`, `sc-transport`, `sc-command` and `sc-runtime`.

**MUST statements:**

- Every `Cargo.toml` under `template/` that names one of the four crates MUST name it by a crates.io version requirement that the published version satisfies.

**MUST NOT statements:**

- At the `v0.1.0` tagged commit the template MUST NOT contain a `path =` or `git =` dependency on any of the four crates.
- At the `v0.1.0` tagged commit the template MUST NOT contain a `[patch.crates-io]` entry for any of the four crates.

### Rationale

A generated project must depend on the four crates by crates.io version ([REQ-RUN-0003](../../requirements.md)), because a path dependency copied into each project can never be upgraded.

### Success Criteria

1. At the tagged commit, `grep -rn "path *=\|git *=\|patch.crates-io"
   template --include='Cargo.toml*'` prints no line that refers to
   `sc-config`, `sc-transport`, `sc-command` or `sc-runtime`.

### Related Documents

- [REQ-RUN-0702](../REQ-RUN-0702/requirements.md): the `v0.1.0` release this record is split from.

---
