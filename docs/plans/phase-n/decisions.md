# Phase-n architect decisions

Format: D<n> — decision — source.

D1 — Panel uses Nuxt UI (ANC-022), floor `>=4.7.0` (first release with the IME composition guard; no upper bound per REQ-RUN-0002). Spike run-zbca (scratch/run-zbca 4cbd039): works under plain Vite and is daemon-served; +~535 kB (130 kB gzip) including router and a Vue bump. Nuxt UI, Tailwind and the router are loaded only by the AI panel entry point of `@synaptic-canvas/runtime-ui` and only in apps generated with `ai` (ANC-016). Tailwind preflight is omitted and the panel's base rules, variables and utilities are confined to the panel root, so the host app's styles are unchanged; a wave-2 test asserts a non-AI page's computed styles are unchanged with the panel loaded. Native IME and the exact minimum stay unverified: wave-2 Playwright covers composition input. npm audit 19→22 is triaged in the wave-2 panel bead. Source: run-zbca findings; pyr, 2026-12-30.
