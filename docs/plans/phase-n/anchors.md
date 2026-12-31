# Phase n anchors (locked by Rand, 2026-12-30)

Source: docs/prd/sc-runtime-ai-extension-prd.md at origin/develop 1edfd73, section 6, verbatim.

- ANC-001 (AI-01): AI is a generation-time option.
- ANC-002 (AI-02): Discover profiles, and keep each session bound to its selected backend and workspace.
- ANC-003 (AI-03): Session commands (create, send, stop, decide) are sc-command operations, available on HTTP, CLI and MCP. Accepted user input is persisted before backend dispatch, and turns within a session are serialized.
- ANC-004 (AI-04): Stream Ollama text and keep completed conversation context.
- ANC-005 (AI-05): Render Codex text and tool activity, and continue through the same native thread.
- ANC-006 (AI-06): Resolve Codex approvals through the matching native request.
- ANC-007 (AI-07): Stop acts on the active run and keeps its transcript.
- ANC-008 (AI-08): Reconnect restores the same run and its pending approvals.
- ANC-009 (AI-09): Recover persisted state after a daemon or child failure.
- ANC-010 (AI-10): The Codex child runs through `sc-invoke`, which owns launch, deadline, cancellation and reaping. Clean shutdown closes streaming connections.
- ANC-011 (AI-11): Keep the panel usable while streaming and under degraded conditions.
- ANC-012 (AI-12): Sessions, runs, events and approvals are stored through `sc-storage`. Each event and its projection commit in one transaction on the existing writer, using `retry_conflict`.
- ANC-013 (AI-13): A profile may add environment variables and command-line arguments for the child, from sc-config or from host CLI overrides. None is required.
- ANC-014 (Rand Q1, verbatim): "named passthrough. We also need the ability to define environment variables for a hook (or cron job) so that different environment variables can be set at runtime. i.e. for cron, defining environment variables set as part of the defined cron job."
  Reading: sc-invoke passes named variables from the parent env to the child (`env_passthrough`, named only, never wholesale). Per-job env comes from a callback: whoever defines a hook or cron job can attach its own env callback to that job, called at each run; the existing app-level `CronApp::env(&schedule)` stays as the default when a job attaches none. No env map is stored in the job row (Rand: "this would be sufficient if the user can set the callback when he defines the cron job").
- ANC-015 (Rand, verbatim): "environment variables should be supported at the sc-invoke layer if they are not today. this is an important detail for hook design as well as launching agent/cli's."
- ANC-016 (Rand, verbatim): "the ai must be defined as an optional addition that is generated if selected. Outside of a few critical traits, enums, structs, not including the ai feature should not add anything significant to the generated product."
- ANC-017 (Rand, verbatim): "the implementation should be designed to allow environment variables and custom command line arguments. I have specifics in mind for particular applications, nothing should be mandetory."
- ANC-018 (Q2 a): sc-invoke gains a session mode (long-lived child, stdin writer, stdout line stream) reusing its spawn, cancel and reap code.
- ANC-019 (Q3 a): all AI code lives in one published crate, sc-ai.
- ANC-020 (Q4 a): the ai option requires a database; any sc-storage backend; tested on SQLite plus the storage contract tests.
- ANC-021 (Q5 a): event replay is a paged sc-command operation events_after(session, cursor); HTTP adds an SSE tail; CLI --follow polls the operation.
- ANC-022 (Q6 a): the panel uses Nuxt UI if the run-zbca spike shows it works under plain Vue/Vite; otherwise the template's own components.
- ANC-023 (Q7): waves 0-4 as approved (0 spikes; 1 sc-invoke env+session, sc-cron per-job env, sc-ai core + fixture adapter; 2 Ollama + panel; 3 Codex, approvals, decision token; 4 template ai option, generation tests, upgrade guide).
