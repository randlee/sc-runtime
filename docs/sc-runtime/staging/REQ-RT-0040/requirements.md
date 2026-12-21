## REQ-RT-0040: `sc-runtime` does not look inside a `Stores` value

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST NOT statements:**

- `sc-runtime` MUST NOT read a field of a `Stores` value.
- `sc-runtime` MUST NOT call a method on a `Stores` value other than a method of a trait in its bounds.
- `sc-runtime` MUST NOT require a trait that describes the contents of `Stores`.

### Rationale

If the framework knew what a store was, it would need sqlx, knowledge of each backend, and an opinion about how many stores exist. Keeping `Stores` opaque keeps all of that in project code. Split from [REQ-RT-0003](../REQ-RT-0003/requirements.md), which makes `Stores` a generic type parameter with only the bounds needed to move it.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-runtime/src`: no `where` clause or trait bound on the `Stores` parameter names a trait defined by `sc-runtime`, no code reads a field of a `Stores` value, and every method called on a `Stores` value belongs to a trait in its bounds.

### Dependencies

**Related:**

- [REQ-RT-0003](../REQ-RT-0003/requirements.md)

---
