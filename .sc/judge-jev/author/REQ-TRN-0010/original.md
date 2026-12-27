## REQ-TRN-0010: `sc-transport` independent of response types

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

The caller chooses `T`. Every failure is a `TransportError` value. No method
of the client panics; [NFR-TRN-0004](requirements.md) owns that rule for
every public function and method of the crate. Split
from [REQ-TRN-0005](requirements.md) on 2026-12-20.

**MUST NOT statements:**

- The crate `sc-transport` MUST NOT depend on any concrete response type such as `Envelope<T>`.

### Rationale

Being generic over `T` keeps `sc-transport` free of any dependency on
`sc-command`, where the response envelope lives; the two crates must stay
independent so either can be used alone ([ADR-TRN-0003](architecture.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-transport/src` finds no mention of `Envelope` or `OpError`.

### Dependencies

**Related:**

- [REQ-TRN-0005](requirements.md)
- [REQ-TRN-0009](requirements.md)

---

