# Anchors - phase-n

Constraints captured during planning. Each anchor is a testable statement written by the orchestrator and approved by the user; the user's verbatim words are kept beneath it as provenance. Every anchor is judged at the planning gate and again at the development gate. Edit `anchors.json`, not this file; this file is rendered.

Intent: `docs/plans/phase-n/intent.md`

| ID | Status | Summary | Stated |
| --- | --- | --- | --- |
| ANC-001 | locked |  | 2026-12-30 |
| ANC-002 | locked |  | 2026-12-30 |
| ANC-003 | locked |  | 2026-12-30 |
| ANC-004 | locked |  | 2026-12-30 |
| ANC-005 | locked |  | 2026-12-30 |
| ANC-006 | locked |  | 2026-12-30 |
| ANC-007 | locked |  | 2026-12-30 |
| ANC-008 | locked |  | 2026-12-30 |
| ANC-009 | locked |  | 2026-12-30 |
| ANC-010 | locked |  | 2026-12-30 |
| ANC-011 | locked |  | 2026-12-30 |
| ANC-012 | locked |  | 2026-12-30 |
| ANC-013 | locked |  | 2026-12-30 |
| ANC-014 | locked |  | 2026-12-30 |
| ANC-015 | locked |  | 2026-12-30 |
| ANC-016 | locked |  | 2026-12-30 |
| ANC-017 | locked |  | 2026-12-30 |
| ANC-018 | locked |  | 2026-12-30 |
| ANC-019 | locked |  | 2026-12-30 |
| ANC-020 | locked |  | 2026-12-30 |
| ANC-021 | locked |  | 2026-12-30 |
| ANC-022 | locked |  | 2026-12-30 |
| ANC-023 | locked |  | 2026-12-30 |

## ANC-001 (docs/prd/sc-runtime-ai-extension-prd.md#AI-01)

Anchor: The AI feature is included in a generated project only when it is selected as an option at generation time.

> AI is a generation-time option.

Said by Rand, AI-01, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_4.1 (template-ai); a bead that generated project gains the ai option (cargo-generate placeholder, conditional ignore, Liquid guards).

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-001 is delivered by sprints 4.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-002 (docs/prd/sc-runtime-ai-extension-prd.md#AI-02)

Anchor: The AI feature discovers the available profiles, and each session stays bound to the backend and workspace selected for it.

> Discover profiles, and keep each session bound to its selected backend and workspace.

Said by Rand, AI-02, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.4 (ai-core), run-phase-n.waves-wave_2.2 (ui-panel), run-phase-n.waves-wave_4.1 (template-ai); a bead that adds the profiles op or session-to-backend/workspace binding, the panel profile selector, or the generated profile config section.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-002 is delivered by sprints 1.4, 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-003 (docs/prd/sc-runtime-ai-extension-prd.md#AI-03)

Anchor: Create, send, stop and decide are sc-command operations exposed on HTTP, CLI and MCP; accepted user input is persisted before it is dispatched to the backend, and turns within one session run one at a time.

> Session commands (create, send, stop, decide) are sc-command operations, available on HTTP, CLI and MCP. Accepted user input is persisted before backend dispatch, and turns within a session are serialized.

Said by Rand, AI-03, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.4 (ai-core), run-phase-n.waves-wave_4.1 (template-ai); a bead that adds the sc-command create/send/stop/decide ops, input persistence or turn serialization, or wires those ops onto HTTP, CLI and MCP.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-003 is delivered by sprints 1.4, 4.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-004 (docs/prd/sc-runtime-ai-extension-prd.md#AI-04)

Anchor: The Ollama backend streams response text and keeps the context of completed conversation turns.

> Stream Ollama text and keep completed conversation context.

Said by Rand, AI-04, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_2.1 (ai-ollama); a bead that adds or changes the Ollama backend adapter.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.1`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-004 is delivered by sprints 2.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-005 (docs/prd/sc-runtime-ai-extension-prd.md#AI-05)

Anchor: The Codex backend renders response text and tool activity, and each later turn of a session continues on the same native Codex thread.

> Render Codex text and tool activity, and continue through the same native thread.

Said by Rand, AI-05, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_3.1 (ai-codex), run-phase-n.waves-wave_2.2 (ui-panel); a bead that adds or changes the Codex backend adapter or renders its response text and tool activity in the panel.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.1`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-005 is delivered by sprints 3.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: Rand 2026-12-31: the panel renders the running agent's activity generically; Codex-specific text and tool-activity mapping and thread continuity are the Codex adapter's (3.1), which ANC-005 is judged on.

## ANC-006 (docs/prd/sc-runtime-ai-extension-prd.md#AI-06)

Anchor: Each Codex approval is resolved by answering the native Codex request it belongs to.

> Resolve Codex approvals through the matching native request.

Said by Rand, AI-06, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_3.1 (ai-codex), run-phase-n.waves-wave_1.4 (ai-core); a bead that adds the Codex approval path or the decide op that resolves approvals.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.1`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-006 is delivered by sprints 3.1, 1.4 (anchor scope); this sprint delivers none of its behaviour

## ANC-007 (docs/prd/sc-runtime-ai-extension-prd.md#AI-07)

Anchor: Stop acts on the session's active run, and the run's transcript is kept after it stops.

> Stop acts on the active run and keeps its transcript.

Said by Rand, AI-07, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.4 (ai-core), run-phase-n.waves-wave_2.1 (ai-ollama), run-phase-n.waves-wave_3.1 (ai-codex); a bead that adds the stop op, active-run tracking, or backend handling of stop and partial transcripts.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.1`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-007 is delivered by sprints 1.4, 2.1, 3.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-008 (docs/prd/sc-runtime-ai-extension-prd.md#AI-08)

Anchor: A reconnecting client gets back the same run and that run's pending approvals.

> Reconnect restores the same run and its pending approvals.

Said by Rand, AI-08, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.4 (ai-core), run-phase-n.waves-wave_2.2 (ui-panel), run-phase-n.waves-wave_2.3 (ai-sse), run-phase-n.waves-wave_4.1 (template-ai); a bead that adds events_after replay, the SSE stream or route, run/approval recovery, or the panel reconnect.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-008 is delivered by sprints 1.4, 2.2, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-009 (docs/prd/sc-runtime-ai-extension-prd.md#AI-09)

Anchor: After a daemon failure or a child process failure, the persisted AI state is recovered.

> Recover persisted state after a daemon or child failure.

Said by Rand, AI-09, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.4 (ai-core), run-phase-n.waves-wave_3.1 (ai-codex); a bead that adds restart recovery of persisted AI state or Codex child-failure handling.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.1`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-009 is delivered by sprints 1.4, 3.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-010 (docs/prd/sc-runtime-ai-extension-prd.md#AI-10)

Anchor: The Codex child process runs through sc-invoke, which owns its launch, deadline, cancellation and reaping, and a clean shutdown closes the streaming connections.

> The Codex child runs through `sc-invoke`, which owns launch, deadline, cancellation and reaping. Clean shutdown closes streaming connections.

Said by Rand, AI-10, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.2 (invoke-session), run-phase-n.waves-wave_2.3 (ai-sse), run-phase-n.waves-wave_3.1 (ai-codex), run-phase-n.waves-wave_4.1 (template-ai); a bead that adds the sc-invoke session mode, launches the Codex child, adds the SSE stream, or mounts the SSE route under drain.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-010 is delivered by sprints 1.2, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: D16 F2 moved the SSE route, drain wiring and SSE tail to template-ai 4.1; ai-sse 2.3 delivers only a Rust stream, judged against ANC-010 in 4.1.

## ANC-011 (docs/prd/sc-runtime-ai-extension-prd.md#AI-11)

Anchor: The AI panel stays usable while a response is streaming and under degraded conditions.

> Keep the panel usable while streaming and under degraded conditions.

Said by Rand, AI-11, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_2.2 (ui-panel); a bead that adds or changes the AI panel UI.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.1`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-011 is delivered by sprints 2.2 (anchor scope); this sprint delivers none of its behaviour

## ANC-012 (docs/prd/sc-runtime-ai-extension-prd.md#AI-12)

Anchor: Sessions, runs, events and approvals are stored through sc-storage, and each event commits in one transaction with its projection on the existing writer, using retry_conflict.

> Sessions, runs, events and approvals are stored through `sc-storage`. Each event and its projection commit in one transaction on the existing writer, using `retry_conflict`.

Said by Rand, AI-12, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.4 (ai-core); a bead that adds AI session/run/event/approval storage rows or the event+projection write path.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.1`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-012 is delivered by sprints 1.4 (anchor scope); this sprint delivers none of its behaviour

## ANC-013 (docs/prd/sc-runtime-ai-extension-prd.md#AI-13)

Anchor: A profile can add environment variables and command-line arguments for its child process, taken from sc-config or from host CLI overrides, and a profile with none of them works.

> A profile may add environment variables and command-line arguments for the child, from sc-config or from host CLI overrides. None is required.

Said by Rand, AI-13, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.1 (invoke-env), run-phase-n.waves-wave_1.4 (ai-core), run-phase-n.waves-wave_3.1 (ai-codex), run-phase-n.waves-wave_4.1 (template-ai); a bead that adds profile env/args, child env plumbing in sc-invoke, the Codex child launch, or the generated profile config section and host CLI overrides.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.2`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-013 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-014

Anchor: sc-invoke passes named variables from the parent env to the child (`env_passthrough`, named only, never wholesale). Per-job env comes from a callback: whoever defines a hook or cron job can attach its own env callback to that job, called at each run; the existing app-level `CronApp::env(&schedule)` stays as the default when a job attaches none. No env map is stored in the job row (Rand: "this would be sufficient if the user can set the callback when he defines the cron job").

> named passthrough. We also need the ability to define environment variables for a hook (or cron job) so that different environment variables can be set at runtime. i.e. for cron, defining environment variables set as part of the defined cron job.

Said by Rand, Rand Q1, verbatim; ANC-014 lock: Rand 2026-12-30 'you could set a callback once and users could use it in the future. | lock anchors.', 2026-12-30. Status: locked. Version 3.

Scope: Sprint beads run-phase-n.waves-wave_1.1 (invoke-env), run-phase-n.waves-wave_1.3 (cron-env), run-phase-n.waves-wave_4.1 (template-ai); a bead that adds sc-invoke env_passthrough or env sources, sc-cron per-job env, or the generated env source adapters. Also run-phase-n.waves-wave_2.7 (doctor-cron): reports saved jobs whose env source is unregistered or not allowed (D4.12).

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.2`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-014 is delivered by sprints 1.1, 1.3, 4.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-015

Anchor: sc-invoke supports setting environment variables for the child process it launches, for use by hooks and by agent and CLI launches.

> environment variables should be supported at the sc-invoke layer if they are not today. this is an important detail for hook design as well as launching agent/cli's.

Said by Rand, Rand, verbatim, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.1 (invoke-env), run-phase-n.waves-wave_1.2 (invoke-session); a bead that adds env setting for children launched by sc-invoke (one-shot or session).

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.3`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.1`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-015 is delivered by sprints 1.1, 1.2 (anchor scope); this sprint delivers none of its behaviour

## ANC-016

Anchor: The AI feature is generated only when selected; a project generated without it contains no more AI code than a few critical traits, enums and structs.

> the ai must be defined as an optional addition that is generated if selected. Outside of a few critical traits, enums, structs, not including the ai feature should not add anything significant to the generated product.

Said by Rand, Rand, verbatim, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_4.1 (template-ai), run-phase-n.waves-wave_2.2 (ui-panel); a bead that gates AI files in generation, or adds the panel's separate ./ai entry point and its dependencies.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-016 is delivered by sprints 4.1, 2.2 (anchor scope); this sprint delivers none of its behaviour

## ANC-017

Anchor: The AI implementation allows environment variables and custom command-line arguments to be set for each application, and requires none of them.

> the implementation should be designed to allow environment variables and custom command line arguments. I have specifics in mind for particular applications, nothing should be mandetory.

Said by Rand, Rand, verbatim, 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.1 (invoke-env), run-phase-n.waves-wave_1.4 (ai-core), run-phase-n.waves-wave_3.1 (ai-codex), run-phase-n.waves-wave_4.1 (template-ai); a bead that adds per-app env or args for child processes, profile fields, or the generated profile config.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.2`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-017 is delivered by sprints 1.1, 1.4, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-018

Anchor: sc-invoke gains a session mode (long-lived child, stdin writer, stdout line stream) reusing its spawn, cancel and reap code.

> q2 - a

Said by Rand, Rand's answer line 'q2 - a' in his 2026-12-30 reply to the phase-n intake questions (transcript e78279b3, line 61233), answering: Q2. Long-lived child processes. How should the Codex app-server child be run? a) a session mode in sc-invoke (recommended), 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.2 (invoke-session); a bead that adds the sc-invoke session mode.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.1`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-018 is delivered by sprints 1.2 (anchor scope); this sprint delivers none of its behaviour

## ANC-019

Anchor: all AI code lives in one published crate, sc-ai.

> q3 - a

Said by Rand, Rand's answer line 'q3 - a' in his 2026-12-30 reply to the phase-n intake questions (transcript e78279b3, line 61233), answering: Q3. The few shared traits and types when AI isn't selected. What may exist outside the AI crate? a) everything in `sc-ai` (recommended), 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.4 (ai-core), run-phase-n.waves-wave_2.1 (ai-ollama), run-phase-n.waves-wave_2.3 (ai-sse), run-phase-n.waves-wave_3.1 (ai-codex), run-phase-n.waves-wave_4.1 (template-ai); a bead that adds or places Rust AI code (sc-ai crate or the generated project's AI wiring).

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_2.2`: ui-panel is TypeScript in packages/sc-runtime-ui; ANC-019 places Rust AI code in the sc-ai crate and does not govern the TS panel.
- `run-phase-n.waves-wave_1.1`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-019 is delivered by sprints 1.4, 2.1, 2.3, 3.1, 4.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-020

Anchor: the ai option requires a database; any sc-storage backend; tested on SQLite plus the storage contract tests.

> q4 -a

Said by Rand, Rand's answer line 'q4 -a' in his 2026-12-30 reply to the phase-n intake questions (transcript e78279b3, line 61233), answering: Q4. Which databases the AI option supports. a) any database, tested on SQLite plus contract tests (recommended), 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_4.1 (template-ai), run-phase-n.waves-wave_1.4 (ai-core); a bead that adds the ai option's database requirement or AI storage across sc-storage backends and its tests.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-020 is delivered by sprints 4.1, 1.4 (anchor scope); this sprint delivers none of its behaviour

## ANC-021

Anchor: event replay is a paged sc-command operation events_after(session, cursor); HTTP adds an SSE tail; CLI --follow polls the operation.

> q5 - a

Said by Rand, Rand's answer line 'q5 - a' in his 2026-12-30 reply to the phase-n intake questions (transcript e78279b3, line 61233), answering: Q5. Event replay outside HTTP. a) paged operation plus an SSE tail (recommended), 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_1.4 (ai-core), run-phase-n.waves-wave_2.3 (ai-sse), run-phase-n.waves-wave_4.1 (template-ai); a bead that adds the events_after op, the SSE stream or route, or the CLI --follow polling.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.2`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-021 is delivered by sprints 1.4, 2.3, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: D16 F2 moved the SSE route, drain wiring and SSE tail to template-ai 4.1; ai-sse 2.3 delivers only a Rust stream, judged against ANC-021 in 4.1.

## ANC-022

Anchor: the panel uses Nuxt UI if the run-zbca spike shows it works under plain Vue/Vite; otherwise the template's own components.

> q6 - a - you can have a dev test a spike now in parallel w/ planning

Said by Rand, Rand's answer line 'q6 - a - you can have a dev test a spike now in parallel w/ planning' in his 2026-12-30 reply to the phase-n intake questions (transcript e78279b3, line 61233), answering: Q6. Nuxt UI risk. a) spike, with that fallback (recommended), 2026-12-30. Status: locked. Version 2.

Scope: Sprint beads run-phase-n.waves-wave_2.2 (ui-panel), run-phase-n.waves-wave_4.1 (template-ai); a bead that chooses the panel component library or adds Nuxt UI to the generated ui package.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.2`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.3`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.4`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.5`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.6`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.7`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.8`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_1.9`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.1`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.3`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.4`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.5`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.6`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_2.7`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_3.1`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour
- `run-phase-n.waves-wave_4.2`: ANC-022 is delivered by sprints 2.2, 4.1 (anchor scope); this sprint delivers none of its behaviour

## ANC-023

Anchor: waves 0-4 as approved (0 spikes; 1 sc-invoke env+session, sc-cron per-job env, sc-ai core + fixture adapter; 2 Ollama + panel; 3 Codex, approvals, decision token; 4 template ai option, generation tests, upgrade guide).

> q7 - approve

Said by Rand, Rand's answer line 'q7 - approve' in his 2026-12-30 reply to the phase-n intake questions (transcript e78279b3, line 61233), answering: Q7. Phase shape. Options: the four-wave shape above (waves 0-4), or a smaller first phase, 2026-12-30. Status: locked. Version 2.

Scope: Plan level only: the phase wave structure (plan.toml [waves] and tracks) as a whole; no individual sprint bead.

Excluded from (not judged; the cell passes as `excluded`):
- `run-phase-n.waves-wave_1.1`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_1.2`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_1.3`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_1.4`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_1.5`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_1.6`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_1.7`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_1.8`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_1.9`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_2.1`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_2.2`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_2.3`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_2.4`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_2.5`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_2.6`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_2.7`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_3.1`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_4.1`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
- `run-phase-n.waves-wave_4.2`: plan-level wave structure; judged on the plan as a whole, not one sprint bead
