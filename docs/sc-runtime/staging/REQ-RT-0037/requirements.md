## REQ-RT-0037: Instance-lock failure other than contention

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

A lock failure other than contention is, for example, permission denied, or
the instance root is not a directory. That kind is not `LockHeld`
([REQ-RT-0007](../REQ-RT-0007/requirements.md)).

`run()` creates the instance root when the path is absent. It rejects an
existing file as `InstanceFailed` and then calls `create_dir_all` before it
opens `daemon.lock`. Whether `sc_transport::instance_root` itself creates a
directory stays with REQ-TRN-0002. This crate creates the directory it is
about to lock. The `InstanceFailed` kind that `run` returns for such a failure
is owned by [REQ-RT-0032](../REQ-RT-0032/requirements.md).

**MUST NOT statements:**

- When `run` fails to open or lock `daemon.lock` for a reason other than lock contention, it MUST NOT call the stores closure.

### Rationale

The caller acts differently on "another daemon is running" than on "the
instance root cannot be used", so the two failures carry different kinds.

Version 1.0.0 is divided from [REQ-RT-0002](../REQ-RT-0002/requirements.md)
version 1.0.0, which held these obligations. Its `InstanceFailed` obligation
was left with REQ-RT-0032, which owns error kinds.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test passes an instance root that is an existing regular file, and asserts `run()` returns the `RuntimeErrorKind::InstanceFailed` kind and the stores closure was never called.
- [ ] A test passes an absent instance-root path, and asserts `run()` creates the directory and starts.

### Dependencies

**Related:**

- [REQ-RT-0002](../REQ-RT-0002/requirements.md)
- [REQ-RT-0007](../REQ-RT-0007/requirements.md)
- [REQ-RT-0032](../REQ-RT-0032/requirements.md)

### Related Documents

The instance-root location is decided by REQ-TRN-0002 in
[the sc-transport requirements](../../../sc-transport/requirements.md).

---
