# Requirement: sc-ai pi_agent_rust backend adapter over RPC streaming

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2027-01-01
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0039: sc-ai pi_agent_rust backend adapter over RPC streaming

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST provide a `pi_agent_rust` backend adapter that starts `pi --mode rpc` as a child process through `sc-invoke` session mode.
- The `pi_agent_rust` backend adapter MUST exchange RPC messages with `pi --mode rpc` over the child process's stdin and stdout.

**MUST NOT statements:**

- The `sc-ai` crate MUST NOT declare a Cargo dependency on the `pi_agent_rust` crate.

### Rationale

ANC-007 (Rand, 2027-01-01): "we can build a pi-agent-rust adapter that uses rpc streaming"; "we aren't linking to pi-agent-rust anyway, we would do simple integration just like claude code/codex cli"; "let's get pi-agent-rust working in phase-<next> and after testing we can add support for pi." The Codex adapter under REQ-AI-0017 is the precedent, and REQ-AI-0017 keeps all process spawning inside `sc-invoke`. Support for the TypeScript `pi` is not built in this phase; it is not forbidden, and a later record may add it. Minimum-version and transcript-test rules are in REQ-AI-0041; sign-in is in REQ-AI-0040.

### Success Criteria

**Acceptance Criteria:**

- [ ] With a fixture `pi --mode rpc` executable on PATH, an `sc-ai` session on a `pi_agent_rust` profile shows the process started by `sc-invoke` session mode and a prompt and reply exchanged over its stdin and stdout.
- [ ] `cargo tree -p sc-ai` lists no `pi_agent_rust` crate.
