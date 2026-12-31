# Phase-n intent

Add an optional AI/chat generation option to sc-runtime, per `docs/prd/sc-runtime-ai-extension-prd.md` (ANC-001..013). AI is generated only if selected; without it the generated app gains nothing beyond a few shared types (ANC-016). All AI code lives in one published crate, `sc-ai` (ANC-019). The option requires a database, any sc-storage backend (ANC-020).

sc-invoke gains named environment passthrough and a long-lived session mode for agent and CLI children (ANC-014, ANC-015, ANC-018). A hook or cron job can attach its own environment callback when it is defined; the app-level callback stays the default (ANC-014). Profiles may set child arguments and environment; none is required (ANC-017).

Session commands are sc-command operations on HTTP, CLI and MCP; replay is a paged `events_after` operation, with an SSE tail on HTTP (ANC-021). The panel uses Nuxt UI if the run-zbca spike shows it works under plain Vue/Vite (ANC-022).

Five waves (ANC-023): 0 spikes; 1 sc-invoke env and session mode, sc-cron per-job env callback, sc-ai core and fixture adapter; 2 Ollama adapter and UI panel; 3 Codex adapter, approvals and decision token; 4 template `ai` option, generation tests, upgrade guide. Architect decisions: decisions.md.
