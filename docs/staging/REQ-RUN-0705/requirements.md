## REQ-RUN-0705: Release `v0.1.0`: fixture matrix resolves crates.io and the spike is absent at the tag

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** Rand Lee  

### Requirement Statement

Split from [REQ-RUN-0702](../REQ-RUN-0702/requirements.md) items 3 and 5 on 2026-12-20 (decision run-phase-j.275). The template CI fixture matrix generates, lints and tests one project per file in `wizard/fixtures/*.json` and is owned by [REQ-RUN-0701](../../requirements.md); this record adds one thing to it. `examples/spike` is the throwaway spike that proved the stack before the crates existed; the obligation to delete it is owned by [REQ-RUN-0103](../../requirements.md), and this record only checks the result at the tag.

**MUST statements:**

- The template CI fixture matrix MUST be green at the `v0.1.0` tagged commit.
- In the fixture-matrix run at the `v0.1.0` tagged commit the generated projects MUST resolve the four crates from crates.io, not from the checkout.
- `examples/spike` MUST be absent at the `v0.1.0` tagged commit.

### Rationale

The release is the point at which generated projects become upgradeable by a normal `cargo update`, so the tagged commit is tested against the published crates.

### Success Criteria

1. The fixture-matrix workflow run for the tagged commit is green, and the
   `Cargo.lock` of a project generated in that run lists the four crates with
   source `registry+https://github.com/rust-lang/crates.io-index`.
2. `git ls-tree -d v0.1.0 examples/spike` prints nothing.

### Related Documents

- [REQ-RUN-0702](../REQ-RUN-0702/requirements.md): the `v0.1.0` release this record is split from.

---
