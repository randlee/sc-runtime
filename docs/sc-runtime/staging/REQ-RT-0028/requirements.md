# Requirement: `DaemonFixture` accessors

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0028: `DaemonFixture` accessors

**Status:** Active  

### Requirement Statement

**MUST statements:**

- A `DaemonFixture` MUST expose an `sc_transport::Client` that is already connected to its daemon's endpoint.
- A `DaemonFixture` MUST expose its daemon's resolved endpoint.
- A `DaemonFixture` MUST expose its daemon's endpoint string.
- A `DaemonFixture` MUST expose the path of its instance root.

### Rationale

The worked example's test ([REQ-RUN-0302](../../../requirements.md)) drives an MCP client as well as REST, which is why the fixture must hand out its endpoint and not only a connected client; the endpoint string lets an isolated-machine test point the CLI binary at the daemon. The string is produced by the endpoint-to-string conversion that `sc-transport` provides ([REQ-TRN-0001](../../../sc-transport/requirements.md)); `sc-runtime` does not format it. Split from [REQ-RT-0006](../REQ-RT-0006/requirements.md).

### Success Criteria

A criterion that spawns a client child process on a developer's host spawns a test helper, never the generated CLI binary ([REQ-RUN-0312](../../../requirements.md)).

**Acceptance Criteria:**

- [ ] A test starts a fixture, calls a project route through the fixture's client, and asserts the expected response.
- [ ] A test spawns a child process with `SC_ENDPOINT` set to the fixture's endpoint string; the child resolves its endpoint through the `sc-transport` resolver, requests a project route, and the test asserts the child received that fixture's response.
- [ ] A test asserts that `endpoint_str()` equals the `Display` of `endpoint()`, and that `instance_root()` is the directory holding the daemon's `daemon.lock`.

### Dependencies

**Related:**

- [REQ-RT-0006](../REQ-RT-0006/requirements.md)

### Implementation Notes

Accessors are `client()`, `endpoint()`, `endpoint_str()`, `instance_root()`, and `shutdown()`. `endpoint_str()` is `Endpoint`'s `Display` (`uds:<path>` or `tcp:<socket-addr>`), which `sc-transport` owns ([REQ-TRN-0001](../../../sc-transport/requirements.md)). The fixture does not format that string and does not invent an endpoint.

### Related Documents

Also related (records not yet importable): [REQ-TRN-0001](../../../sc-transport/requirements.md).