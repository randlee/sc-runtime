# Phase-o intent

Add two more sc-ai backends, each driven as a child process through sc-invoke session mode, the way the Codex adapter is:

- **Claude Code** (ANC-001, ANC-002, ANC-005): `claude -p` with stream-json input and output. Only documented interfaces are used; the one control exchange is the can_use_tool control_request answered by its control_response (ANC-002 v2, D28); no other control message is sent or handled.
- **pi_agent_rust** (ANC-007): `pi --mode rpc`, streaming over stdin and stdout, with no Cargo dependency on it. TypeScript pi comes later, after this adapter is tested.

Across backends:

- The native session id for a new session is a UUID made from a ULID, so it carries its start time. A resumed session uses the stored id. Codex uses this scheme if it accepts a client id (ANC-003).
- Each harness reads its permission mode from sc-config. New and resumed sessions use it, the default is ask, and full auto-approve is supported for long unattended jobs (ANC-004).
- Each adapter declares a minimum CLI version. Tests replay recorded transcripts through a fake child process (ANC-006).
- EventSink flushes batched text within 100 ms, so short replies stream live (ANC-008).

Older follow-ups run-mpd7, run-l75e, run-np31 and run-tj2y land in wave 1 (ANC-009).

Three waves:

1. Shared sc-ai pieces (time flush, session-id helper, permission-mode config type), plus the four follow-ups.
2. The Claude Code and pi_agent_rust adapters, and the Codex permission mode, in parallel.
3. Template wiring for the new profiles and config keys, the upgrade guide, and live-run evidence.

Architect decisions: decisions.md.
