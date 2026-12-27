# Requirement: Error details never carry secret values

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** Rand  

---

## REQ-RUN-0707: Error details never carry secret values

**Status:** Active  

### Requirement Statement

**MUST NOT statements:**

- sc-runtime code MUST NOT pass a secret value as a typed parameter to an sc-error constructor.

### Rationale

`sc-error` redacts nothing: `to_json()` sends the message, arguments, details, hints and every source, so a secret passed to a constructor reaches every client that receives the error (sc-error 0.2.0 strategies guide, section 7 "Sensitive data"). Naming the thing, such as the config key, instead of its value keeps the error useful without the secret. Owner decision ANC-006 (2026-12-27) puts every published crate and the template on `sc-error`, so the rule applies to all of them.

### Success Criteria

**Acceptance Criteria:**

- [ ] Review of `crates/*/src` and the template source finds no call to an sc-error constructor whose typed parameter is a secret value; each error about a secret names its config key or credential name instead.
- [ ] A test configures a config value marked secret with a known string, triggers the error about that value, and asserts that neither the error's message nor its `to_json()` output contains the string.
- [ ] A test triggers a connection failure with a connection URL that contains a known password and asserts that the error's `to_json()` output does not contain the password.

### Dependencies

**Related:**

- NFR-RUN-0009
- ADR-RUN-0006