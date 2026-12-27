## REQ-RT-0011: `Host` allow-list on a TCP listener

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- When `DaemonConfig.allowed_hosts` is non-empty and the listener is TCP, the router MUST answer a request whose `Host` header matches no entry with status 400 and a failure envelope whose `error` is an sc-error/1 document with code `RUNTIME.HOST_REJECTED` and class `INVALID_INPUT`.

**MUST NOT statements:**

- When `DaemonConfig.allowed_hosts` is empty, the router MUST NOT check the `Host` header.
- When the listener is a Unix domain socket, the router MUST NOT check the `Host` header.

### Rationale

A browser reaching the daemon through a proxy sends the public name in `Host`; a DNS-rebinding page sends its own. The list is data in `DaemonConfig`, so each app names its hosts. Empty keeps the 0.6.0 behaviour. A socket file is not reachable by DNS rebinding ([ADR-TRN-0005](../sc-transport/architecture.md)). The sc-command class-to-status table has no 403 class ([REQ-CMD-0022](../../../sc-command/requirements.md)), so the rejection has class `INVALID_INPUT`; `RUNTIME.HOST_REJECTED` is declared in the `error_codes!` invocation of `RuntimeError` ([REQ-RT-0007](../REQ-RT-0007/requirements.md)). An entry is `host`, which matches any port, or `host:port`, which matches that port only: the rule rmcp documents.

### Success Criteria

**Acceptance Criteria:**

- [ ] A core test with `allowed_hosts = ["btit.example.com", "localhost:7600"]` asserts `evil.example` gets 400 and `RUNTIME.HOST_REJECTED`, `btit.example.com:1` is accepted, `localhost:7600` is accepted and `localhost:7601` is rejected.
- [ ] A core test with an empty list asserts a request with `Host: evil.example` reaches a project route.
- [ ] A core test with a Unix domain socket listener and a non-empty list asserts a request with `Host: evil.example` reaches a project route.
- [ ] An adapter test starts `DaemonFixture` on `tcp:127.0.0.1:0` with `allowed_hosts` set and asserts a reqwest request with an explicit `Host` header gets a project route's envelope.

### Dependencies

**Related:**

- [REQ-RT-0004](../REQ-RT-0004/requirements.md)
- [REQ-RT-0012](../REQ-RT-0012/requirements.md)

### Related Documents

ADR-TRN-0005 in `docs/sc-transport/architecture.md`: a socket file is not reachable by DNS rebinding.

---
