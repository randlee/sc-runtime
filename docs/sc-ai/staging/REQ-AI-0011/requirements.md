# Requirement: Secret profile values are redacted

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0011: Secret profile values are redacted

**Status:** Proposed

### Requirement Statement

**MUST NOT statements:**

- `sc-ai` MUST NOT write a secret value into a log or an error.

### Rationale

AI-13 requires values marked secret to be redacted from logs and errors. D8 A-1 supersedes D7.5: the secret type travels with the sc-invoke launch fragment, and redaction is enforced where a value is rendered.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test with a fake child and a profile holding a secret captures the logs and the returned errors and finds no secret value in them.
