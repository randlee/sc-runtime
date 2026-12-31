# Requirement: Approval card states

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-UI-0009: Approval card states

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The approval card MUST show the approval's state as pending, acknowledged, declined, Expired or Unknown.

**MUST NOT statements:**

- The approval card MUST NOT show acknowledged before the backend confirms completion of the decision.

### Rationale

AI-06 and D12 (14): the UI distinguishes a submitted decision from a resolved prompt and shows explicit uncertainty.

### Success Criteria

**Acceptance Criteria:**

- [ ] Fixture runs drive each of the five states and a Playwright test observes each label.
- [ ] With the fixture holding back confirmation, the card does not show acknowledged.
