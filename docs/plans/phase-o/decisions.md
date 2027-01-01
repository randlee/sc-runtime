# Phase-o architect decisions (pyr)

Rulings made during planning; each is reversible and is reported at phase end.

| Id | Decision | Source |
|---|---|---|
| D1 | The Claude adapter's CLI flag set follows the owner's answer on ANC-002. The plan needs `--verbose`, `--include-partial-messages`, `--model` and `--mcp-config` in addition to the listed interfaces. Decision bead run-phase-o.4. Until the owner answers, ai-claude uses only what ANC-002 and REQ-AI-0038 list. | records pass 1, slice 1 |
| D2 | The sc-error floor stays `>=0.2.3`. `conformance::full_failure()` exists in 0.2.3 (conformance.rs:45), so run-tj2y needs no raise and no record changes. | pass 1, slices 2–7 |
| D3 | NFR-RUN-0003 gains a `ulid` row (minimum version only) for REQ-AI-0037. | pass 1, slice 3 |
| D4 | REQ-INV-0013 is amended so the session caller can set the line limit, with a 64 KiB default. Claude and pi lines carrying tool results exceed 64 KiB. | pass 1, slice 2 |
| D5 | REQ-AI-0013 gains `AI.CLAUDE_UNAUTHENTICATED` for REQ-AI-0040. | pass 1, slice 1 |
| D6 | The time flush stays in EventStream::recv. The sc-ai run loop that commits events to the log awaits recv for the whole run, so the 100 ms deadline bounds time-to-log. The test asserts on events_after, not on recv. | pass 1, slice 1 |
| D7 | Claude Stop = Session::kill, and the next send respawns with `--resume`. This needs no sc-invoke signal API. ANC-002 allows SIGINT/SIGTERM but does not require them. | pass 1, slice 2 |
| D8 | pi must support ask (REQ-AI-0036 default). If the pinned RPC mode has no approval prompt, the wave-2 design stops and reports to the architect before writing code. It must not refuse ask. | pass 1, slice 1 |
| D9 | run-mpd7 cites REQ-INV-0007 (one-shot), not REQ-INV-0015. Its test synchronises on a pid file and the Supervisor seam, with no sleeps. REQ-INV-0007's "1 ms timeout" criterion is a flaky-test risk, filed as decision bead run-phase-o.1. | pass 1, slice 2 |
| D10 | The cron fixture is sqlite, cron true, ui none, so it needs no port-map entry (REQ-RUN-0365, REQ-RUN-0380). | pass 1, slice 4 |
| D11 | run-tj2y is test code only, with no registered operation, so REQ-RUN-0302's single worked example holds. | pass 1, slice 3 |
| D12 | REQ-AI-0041 reads "each CLI backend adapter" (the stricter reading), so Codex also declares a minimum version. Its existing fake-child tests count as transcript replay. | pass 1, slice 1 |
| D13 | The sc-ai facade (lib.rs re-exports, boundaries manifest, API snapshot) is its own wave-3 track, after both adapters. That keeps owned paths disjoint in wave 2 (REQ-RUN-0381). | pass 1, slice 4 |
| D14 | Existing drift outside phase o is filed as decision beads and not fixed in this phase: REQ-RUN-0001 omits sc-ai, REQ-RUN-0354 omits the daemon's sc-ai edge, and REQ-RT-0001/ADR-RT-0001/ADR-RT-0005 say eight DaemonBuilder methods where NFR-RT-0001 says ten. | pass 1, slices 3, 5 |
| D15 | Claude Ask mode: the adapter serves its one permission-prompt MCP tool itself, per session, on a loopback listener inside crates/sc-ai/src/claude/, using the sc-command server feature sc-ai already depends on; passed by --mcp-config. Never on the daemon router, so REQ-RT-0027's 30 s handler timeout and REQ-RT-0020's one-listener rule do not apply. ADR-AI-0001 bars an HTTP server stack in sc-ai, so this needs the owner decision run-phase-o.6 (ADR ratification is Rand's). Until answered, ai-claude lands Auto first and holds the Ask deliverable; wave-2 design verifies sc-command exposes what it needs without a new dependency. | pass 2, slices A, C |
| D16 | REQ-RUN-0357 forbids cron in default features; the template enables it when cron is true, and the new cron fixture is the first render to show it. Owner decision bead run-phase-o.5; the plan assumes the record is amended to apply only to cron false renders. gen-cron-fixture cites it. | pass 2, slice B |
| D17 | gen-path cited REQ-RUN-0383 (just lint), which does not cover test-generation PATH. Its source is the owner-filed follow-up run-l75e. | pass 2, slice B |
| D18 | The "harness sc-config variable" of REQ-AI-0036 is the profile's permission entry; each profile is one harness configuration, matching REQ-RUN-0724. | pass 2, slice C |
| D19 | ai-session-core adds ulid to allowed_dependencies in boundaries/sc-ai/sc-ai.toml (REQ-RUN-0005) in wave 1; ai-facade edits only the export list in wave 3. | pass 2, slice D |
| D20 | template-ai-backends raises the sc-ai version in template/workspace.template.toml so ClaudeAdapter and PiAdapter resolve for consumers. | pass 2, slice C |
| D21 | invoke-grandchild follows REQ-INV-0007's owner ruling: the grandchild's exit is shown by end of file on its inherited stdout and stderr; only the child is checked by pid. | pass 2, slice A |
| D22 | REQ-AI-0038 allows SIGINT/SIGTERM only, and Session::kill sends SIGKILL. invoke-line-limit adds Session::terminate (SIGTERM to the group); ai-claude stops with it and never calls kill. sc-invoke's own drop-time group kill (REQ-INV-0015) is sc-invoke's cleanup guarantee, not the adapter's use of a claude interface. | pass 2, slice A |
| D23 | REQ-AI-0013's catalog term names the eight codes that record requires; error.rs's other codes come from other records. The term text was corrected from "closed list". AI.CLAUDE_UNAUTHENTICATED is normative through statement 1 via the term. | pass 2, slice A |
