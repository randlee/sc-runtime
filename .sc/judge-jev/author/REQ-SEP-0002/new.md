## REQ-SEP-0002: Frozen Python value class `ScError`

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

The crate provides a Python class `ScError` built from an `sc_error::Error`.

**MUST statements:**

- Assigning to any attribute of an `ScError` instance MUST raise a Python `AttributeError`.
- An `ScError` built from an `sc_error::Error` MUST expose the attributes `code`, `class_`, `severity`, `message`, `details` and `hints`, each equal to its document field in that error's sc-error/1 document.
- The `code` attribute of an `ScError` MUST be a Python `str`.
- The `to_json()` method of an `ScError` MUST return a string equal to the string `Error::to_json` returns for the `sc_error::Error` it was built from.

### Rationale

Owner words, ANC-008: "We can build Python and typescripts on the new repo, I
would recommend prototyping these as separate modules/tools as part of your
plan and we will move to sc-error repo." sc-error 0.2.0 guidance, strategies
section 8: a Python library returns "either the result or an error value with
code, message, details and hints". A code containing a dot cannot be a Python
attribute, so codes stay text. `class` is a Python keyword, so the attribute
that carries the `class` key is named `class_` (PEP 8 trailing underscore);
the JSON key stays `class` (architect decision, 2026-12-27).

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python test assigns to an attribute of an `ScError` and asserts `AttributeError` is raised.
- [ ] A Python test builds an `ScError` from an error and asserts each of the six attributes equals its document field in that error's sc-error/1 document, with `class_` equal to the `class` key.
- [ ] A Python test asserts `code` of an `ScError` whose code contains a dot is a `str` equal to that code.
- [ ] A Python test asserts `to_json()` equals `Error::to_json` of the source error.

### Related Documents

**External References:**

- [ANC-008](../plans/phase-m/anchors.json)

---
