## REQ-RT-0003: The project's `Stores` type is opaque to `sc-runtime`

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- In `sc-runtime`, `Stores` MUST be a generic type parameter of `DaemonBuilder`.
- The only bounds on the `Stores` parameter MUST be those needed to move a `Stores` value into the closures and across the async runtime, such as `Send`, `'static` and `Clone`.

### Rationale

`Stores` is a plain struct defined by the generated project, for example one holding a SQLite store and a Postgres store. Which route uses which store is a project decision. If the framework knew what a store was, it would need sqlx, knowledge of each backend, and an opinion about how many stores exist. Keeping `Stores` opaque keeps all of that in project code, and lets a project with no database use the crate. The exact bounds are pinned with the closure signatures by the contract sprint. Split from the original record: the ban on reading the contents of a `Stores` value is [REQ-RT-0040](../REQ-RT-0040/requirements.md), how the `Stores` value flows to the closures is [REQ-RT-0038](../REQ-RT-0038/requirements.md), and the ban on opening a database pool or running a migration is [REQ-RT-0039](../REQ-RT-0039/requirements.md). `sc-runtime` does not depend on `sqlx`; that rule and its two checks (the `cargo tree` command and the boundary manifest entry) are stated once, in NFR-RT-0002.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test in `crates/sc-runtime` runs a daemon with `Stores = ()` and another with a test-local struct that implements no trait beyond the pinned bounds; both compile and serve a request.

### Dependencies

**Related:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md)
- [REQ-RT-0038](../REQ-RT-0038/requirements.md)
- [REQ-RT-0039](../REQ-RT-0039/requirements.md)
- [REQ-RT-0040](../REQ-RT-0040/requirements.md)

### Related Documents

NFR-RT-0002 (`docs/sc-runtime/staging/NFR-RT-0002/requirements.md`), not yet in Raptor format, states that `sc-runtime` does not depend on `sqlx`.

---
