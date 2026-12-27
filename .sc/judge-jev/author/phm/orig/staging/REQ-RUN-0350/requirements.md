# Requirement: Operation responses have the envelope shape

**Status:** Active  
**Version:** 2.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## REQ-RUN-0350: Operation responses have the envelope shape

**Status:** Active  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-003; ruling pyr R2): a failed operation's `error` value is the sc-error/1 document that REQ-CMD-0002 defines, in place of an `OpError` object.

This is a property of a project generated from `template/`. Split from REQ-RUN-0203 items 1 to 3 on 2026-12-19. These obligations cover responses whose content comes from a service function; REQ-RUN-0203 owns the open question for framework-generated responses.

**MUST statements:**

- Every operation response of a generated project, on every surface, MUST be a JSON object whose set of keys is exactly {`version`, `ok`, `data`, `error`}.
- Every operation response of a generated project MUST be produced by serialising the type `Envelope<T>` of the `sc-command` crate.
- On success, the envelope MUST be `{"ok": true, "data": <the operation's response struct>, "error": null}` apart from its `version` key.
- On failure, the envelope MUST be `{"ok": false, "data": null, "error": <an sc-error/1 document>}` apart from its `version` key, where that document has exactly the keys that REQ-CMD-0002 defines.

### Rationale

This is the sc-ai-cli envelope. Agents are the main consumers of these CLIs and APIs. One response shape, with an explicit `ok`, a typed `code` to branch on and a `suggested_action` to recover with, means an agent needs one parser and one error-handling path. `OpError` has the five fields `kind`, `code`, `message`, `details` and `suggested_action`; REQ-CMD-0002 decides which keys appear in its JSON form.

### Success Criteria

**Acceptance Criteria:**

- [ ] Each envelope that the REQ-RUN-0203 test obtains for an existing and for a missing widget has exactly the keys `version`, `ok`, `data`, `error`.
- [ ] For the existing widget, `ok` equals `true`, `data` holds the widget and `error` equals `null`.
- [ ] For the missing widget, `ok` equals `false`, `data` equals `null`, and `error` holds exactly the keys that REQ-CMD-0002 defines.

### Dependencies

**Requires:**

- REQ-CMD-0001
- REQ-CMD-0002

**Related:**

- REQ-RUN-0203

### Implementation Notes

The type and value of `version` are those of REQ-CMD-0001: the JSON string `"1"`. (Recorded as open in REQ-RUN-0203 before 2026-12-19; REQ-CMD-0001 decides it.)

Whether `details` and `suggested_action` are present as `null` or omitted when they are empty is owned by REQ-CMD-0002, which decides that all five keys are always present and that `details` and `suggested_action` are JSON `null` when empty.
