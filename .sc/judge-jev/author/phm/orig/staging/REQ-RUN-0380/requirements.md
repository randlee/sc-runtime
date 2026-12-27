# Requirement: The `port` answer and the committed port map

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0380: The `port` answer and the committed port map

**Status:** Active  

### Requirement Statement

Owner ruling run-phase-j.3 (Rand, 19 Dec 2026, "refuse used ports"): there is no default port; the port map of ports already used is the committed file `docs/port-map.md` in the sc-runtime repository, read by `scripts/new_project.py` and the wizard. `port` is the eighth option of [REQ-RUN-0366](../REQ-RUN-0366/requirements.md).

**MUST statements:**

- When `ui` is not `none`, the schema MUST reject an answers object that has no `port`.
- When the answers object's `port` is listed in `docs/port-map.md`, the wizard and `scripts/new_project.py` MUST refuse it with an agent-error line that names the port.

**MUST NOT statements:**

- When `ui` is `none`, the wizard MUST NOT ask the `port` question.
- When `ui` is `none`, the rendered `config/default.json` MUST NOT contain an `endpoint`.

### Rationale

Rand, 18 Dec 2026: "every app needs a different port we do not want to set a default port. we should consider defining a port map of ports already used." A committed map is the same for every user of the repository. With `ui` `none` the project serves no browser presentation, so it needs no TCP port.

### Success Criteria

**Acceptance Criteria:**

- [ ] `tests/unit/wizard/test_port_map.py`: a port listed in `docs/port-map.md` is refused by the wizard and by `scripts/new_project.py`, and the error line names the port; a port absent from the map is accepted.
- [ ] A unit test under `tests/unit/` validates answers objects against the schema: with `ui` `web` or `web-desktop` and no `port`, validation fails; with `ui` `none` and no `port`, it succeeds.
- [ ] Rendering `wizard/fixtures/none.json` yields a `config/default.json` with no `endpoint` key.
- [ ] Inspect `wizard/wizard.json`: the `port` question is shown only when `ui` is not `none`.
- [ ] Every fixture under `wizard/fixtures/` whose `ui` is not `none` carries a `port` absent from `docs/port-map.md`.

### Dependencies

**Related:**

- REQ-RUN-0365
- REQ-RUN-0366

### Related Documents

The key-set test of [REQ-RUN-0402](../../requirements.md) covers `port`; that record does not yet import.
