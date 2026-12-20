# Requirement: `RuntimeError` implements `Clone`, `PartialEq` and `Eq`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** Rand Lee  

---

## REQ-RT-0044: `RuntimeError` implements `Clone`, `PartialEq` and `Eq`

**Status:** Active  

### Requirement Statement

**MUST statements:**

- `RuntimeError` MUST implement `Clone`.
- `RuntimeError` MUST implement `PartialEq`.
- `RuntimeError` MUST implement `Eq`.

### Rationale

`RuntimeError` already implements `Clone`, `PartialEq` and `Eq` in the published crate. Removing any of them is a semver-major change and takes away a use consumers may rely on, such as copying an error into a report or comparing two errors in a test. The type itself, its `kind()` and its retained cause are [REQ-RT-0007](../REQ-RT-0007/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A compile-time assertion in the `sc-runtime` tests, beside `error_is_a_std_error`, checks `RuntimeError: Clone + PartialEq + Eq`; `cargo test -p sc-runtime` builds and passes.

### Dependencies

**Requires:**

- [REQ-RT-0007](../REQ-RT-0007/requirements.md) `RuntimeError`.

### Implementation Notes

`RuntimeError` derives `Clone`, `PartialEq` and `Eq` over all its fields. The retained I/O failure is held in the internal `IoCause` wrapper, which shares one `std::io::Error` behind an `Arc` and compares the I/O error kind, OS error code and display text, because `std::io::Error` is neither `Clone` nor `PartialEq`. The retained `TransportError` of `sc-transport` also implements `Clone`, `PartialEq` and `Eq`.

### Related Documents

**Requirements:**

- [REQ-RT-0007](../REQ-RT-0007/requirements.md)