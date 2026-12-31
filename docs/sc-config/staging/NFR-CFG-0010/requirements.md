# Requirement: Configuration change notification API

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## NFR-CFG-0010: Configuration change notification API

**Status:** Proposed

### Requirement Statement

**MUST NOT statements:**

1. `sc-config` MUST NOT offer configuration change notifications through callbacks, channels or subscriptions.

### Rationale

Change notification is outside the configuration crate's API scope.

### Success Criteria

1. Inspection of the crate's public API finds no callback, channel or subscription for configuration change notifications.
