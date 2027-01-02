# Anchors - phase-o

Constraints captured during planning. Each anchor is a testable statement written by the orchestrator and approved by the user; the user's verbatim words are kept beneath it as provenance. Every anchor is judged at the planning gate and again at the development gate. Edit `anchors.json`, not this file; this file is rendered.

Intent: `docs/plans/phase-o/intent.md`

| ID | Status | Summary | Stated |
| --- | --- | --- | --- |
| ANC-001 | locked | Claude Code backend via claude -p stream-json | 2027-01-01 |
| ANC-002 | locked | documented Claude interfaces plus the can_use_tool approval exchange | 2027-01-01 |
| ANC-003 | locked | ULID-derived UUID native session ids | 2027-01-01 |
| ANC-004 | locked | per-harness permission mode in sc-config; auto-approve | 2027-01-01 |
| ANC-005 | locked | typed sign-in error before run | 2027-01-01 |
| ANC-006 | locked | minimum CLI version; transcript-replay tests | 2027-01-01 |
| ANC-007 | locked | pi_agent_rust adapter over RPC, child process | 2027-01-01 |
| ANC-008 | locked | EventSink 100 ms time flush | 2027-01-01 |
| ANC-009 | locked | four older follow-ups in wave 1 | 2027-01-01 |

## ANC-001

Anchor: sc-ai MUST provide a Claude Code backend adapter that drives the claude CLI in -p stream-json input and output mode as a child process spawned through sc-invoke session mode.

> 1. yes (to: phase o adds a Claude Code backend to sc-ai that drives claude -p in stream-json mode as a child process)

Said by Rand, phase-o intake 2027-01-01, 2027-01-01. Status: locked. Version 1.

Summary: Claude Code backend via claude -p stream-json

Scope: beads adding crates/sc-ai/src/claude/**, or a Claude profile backend kind

Deterministic check to pair with the development gate: grep -rn 'stream-json' crates/sc-ai/src/claude; test drives a fake claude child through spawn_session

## ANC-002

Anchor: The Claude Code adapter MUST NOT send or parse any control_request or control_response message except the can_use_tool control_request and its control_response, which carry approvals in Claude's output stream; it MUST use only stream-json messages, --input-format stream-json, --output-format stream-json, --verbose, --include-partial-messages, --model, --session-id, --resume, --permission-prompt-tool or --permission-mode, SIGINT, SIGTERM and claude auth status.

> 2. yes (to: use only documented interfaces: stream-json, --session-id/--resume, --permission-prompt-tool, SIGINT/SIGTERM and claude auth status; never the undocumented control_request protocol)

> v2: yes:  allows the single can_use_tool approval exchange in Claude's output stream

> v3: 1. yes (to: add --input-format stream-json, --output-format stream-json, --verbose, --include-partial-messages and --model by name)

Said by Rand, phase-o intake 2027-01-01; amended by Rand 2027-01-01 (run-phase-o.4) and again for the streaming flags. Status: locked. Version 3.

Summary: documented Claude interfaces plus the can_use_tool approval exchange

Scope: beads touching crates/sc-ai/src/claude/**

Deterministic check to pair with the development gate: `grep -rn 'can_use_tool' crates/sc-ai/src/claude` matches, and `grep -rnE '"subtype": *"(interrupt|initialize|set_permission_mode|set_model|mcp_message)"' crates/sc-ai/src` returns nothing (no other control request is sent or handled).

## ANC-003

Anchor: When sc-ai starts a new Claude or pi_agent_rust session it MUST generate the native session id as a UUID made from a new ULID's 16 bytes, so the id carries its start time; a resumed session MUST use the id stored on the session; Codex MUST use the same scheme only if its app-server accepts a client-chosen thread id.

> can we pick a ulid and cast it to uuid so in includes a timestamp of when it started?  (same for codex if this works) ... we would use a uuid from storage if session is resumed.  if it works to pick a uuid that is fine.

Said by Rand, phase-o intake 2027-01-01, 2027-01-01. Status: locked. Version 1.

Summary: ULID-derived UUID native session ids

Scope: beads that create or resume a backend session (claude, pi, codex adapters)

Deterministic check to pair with the development gate: unit test: generated id parses as a UUID whose first 48 bits equal the ULID timestamp; resume test passes the stored id

## ANC-004

Anchor: Each backend harness (Codex, Claude Code, pi_agent_rust) MUST read its permission mode from an sc-config variable, apply it to new and resumed sessions, default to ask when unset, and support a full auto-approve mode in which no tool call waits for a human decision.

> we need to be able to run it auto-approve (same for codex).  it is fine to support approval modes just like the cli do, but running continuously on a big job we must be able to run it auto-approve. ... we should save permission mode as sc-config variable so once it is set for a particular harness it will use the defined mode in new sessions (and resumed sessions).  it should probably start in ask.

Said by Rand, phase-o intake 2027-01-01, 2027-01-01. Status: locked. Version 1.

Summary: per-harness permission mode in sc-config; auto-approve

Scope: beads touching sc-ai profiles, the codex/claude/pi adapters' approval handling, or sc-ai config keys

Deterministic check to pair with the development gate: test: with auto mode configured, a scripted tool-approval request completes with no decide call; unset config yields ask

## ANC-005

Anchor: Before starting a Claude Code run, sc-ai MUST check sign-in with claude auth status and, when it reports not signed in, MUST return a typed AI error without starting the run; sc-ai MUST accept both API-key and login authentication.

> 5. yes (to: before each start sc-ai checks sign-in with claude auth status and returns a typed error instead of hanging; consumers choose an API key or a login)

Said by Rand, phase-o intake 2027-01-01, 2027-01-01. Status: locked. Version 1.

Summary: typed sign-in error before run

Scope: beads touching the Claude adapter start path or AI error codes

Deterministic check to pair with the development gate: test: fake claude auth status exiting 1 yields the typed AI error and no run row in Running state

## ANC-006

Anchor: Each new CLI backend adapter MUST declare a minimum supported CLI version with no upper bound, and its automated tests MUST replay recorded transcripts through a fake child process with no live network or credentials.

> 6. yes (to: the adapter states a minimum claude CLI version with no upper bound; tests replay recorded stream-json transcripts through a fake child so they are deterministic; one manual live run, outside CI)

Said by Rand, phase-o intake 2027-01-01, 2027-01-01. Status: locked. Version 1.

Summary: minimum CLI version; transcript-replay tests

Scope: beads adding adapter tests or CLI version checks under crates/sc-ai

Deterministic check to pair with the development gate: grep for a minimum-version constant; tests spawn a fixture child, no sleeps, no network

## ANC-007

Anchor: sc-ai MUST provide a pi_agent_rust backend adapter that drives pi --mode rpc over stdin and stdout as a child process through sc-invoke session mode, with no Cargo dependency on pi_agent_rust; support for the TypeScript pi is not built in this phase.

> 7a - we can build a pi-agent-rust adapter that uses rpc streaming. ... we aren't linking to pi-agent-rust anyway, we would do simple integration just like claude code/codex cli. ... let's get pi-agent-rust working in phase-<next> and after testing we can add support for pi.

Said by Rand, phase-o intake 2027-01-01, 2027-01-01. Status: locked. Version 1.

Summary: pi_agent_rust adapter over RPC, child process

Scope: beads adding crates/sc-ai/src/pi/** or a pi profile backend kind

Deterministic check to pair with the development gate: cargo tree -p sc-ai shows no pi_agent_rust; test drives a fake pi child over spawn_session

## ANC-008

Anchor: sc-ai's EventSink MUST flush pending batched text to the event log no later than 100 ms after the first unflushed text arrives, in addition to flushing at 4096 bytes and before a non-text event.

> 8. yes (to: EventSink also saves batched text every 100 ms, not only at 4 KB, so short replies stream live)

Said by Rand, phase-o intake 2027-01-01, 2027-01-01. Status: locked. Version 1.

Summary: EventSink 100 ms time flush

Scope: beads touching crates/sc-ai/src/adapter.rs EventSink

Deterministic check to pair with the development gate: test with a paused Tokio clock: text under 4 KB is committed after advancing 100 ms and not before

## ANC-009

Anchor: Phase o MUST deliver beads run-mpd7, run-l75e, run-np31 and run-tj2y in wave 1.

> can you add these items to phase-o as well: run-mpd7 ... run-l75e ... run-np31 ... run-tj2y ... 9. are these the historical issues?  if so, yes

Said by Rand, phase-o intake 2027-01-01, 2027-01-01. Status: locked. Version 1.

Summary: four older follow-ups in wave 1

Scope: wave-1 beads of phase o

Deterministic check to pair with the development gate: bd show of each bead is closed with a commit on integrate/phase-o
