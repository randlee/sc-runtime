# Requirement: Validate cached directory configuration on request

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CFG-0048: Validate cached directory configuration on request

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `DirectoryCache` MUST compare the current stamp of every candidate file, including absent paths, with its cached stamp on every request for a cached directory.
- `DirectoryCache` MUST return the directory configuration selected by that comparison: the cached value without source loads or parsing when all stamps are unchanged, or a value rebuilt for only the requested directory when any candidate file appears, changes or disappears.
- `DirectoryCache` MUST form each stamp from modification time, length and file identity (device and inode) on Unix, and from modification time and length only on Windows.

### Rationale

Modification time, size and file identity detect stale directory configuration without reloading unchanged files. Same-second races are accepted; this record makes no stronger detection guarantee.

Documented limitation: Windows provides no file identity in the stamp, so on Windows a replacement file with the same modification time and length as the file it replaces is not detected (phase-n decision D16 F6 / D27.1).

### Success Criteria

- Scripted stamps verify that each candidate path is checked on each cached-directory request, including paths absent at the previous request.
- Equal stamps return the cached value with zero source loads and zero parsing.
- Controlled changes in modification time, size or file identity, and controlled appearance or removal of a candidate, rebuild the requested directory without rebuilding another cached directory.
- On Unix, a controlled replacement with equal modification time and length but a different device or inode rebuilds the requested directory; on Windows, the stamp comparison reads only modification time and length, and the same replacement returns the cached value.
- Checks use controlled stamp inputs and counted source loads, without sleeps or real filesystem timing races.
