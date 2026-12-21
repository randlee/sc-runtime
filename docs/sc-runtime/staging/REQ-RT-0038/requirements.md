## REQ-RT-0038: The `Stores` value flows only from the stores closure to the project closures

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- `sc-runtime` MUST obtain the `Stores` value only from the stores closure.
- `sc-runtime` MUST pass the `Stores` value to the routes closure.
- When the project supplies an MCP closure, `sc-runtime` MUST pass the `Stores` value to the MCP closure.

**MUST NOT statements:**

- `sc-runtime` MUST NOT do anything with the `Stores` value other than pass it to the routes closure and the MCP closure.

### Rationale

Which route uses which store is a project decision, so the framework only carries the value the project built to the project code that uses it. Split from [REQ-RT-0003](../REQ-RT-0003/requirements.md), which keeps the `Stores` type opaque.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test asserts the value produced by the stores closure is the value the routes closure and the MCP closure receive (the stores closure returns a struct holding a unique token; both closures assert the token).

### Dependencies

**Related:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md)
- [REQ-RT-0003](../REQ-RT-0003/requirements.md)

---
