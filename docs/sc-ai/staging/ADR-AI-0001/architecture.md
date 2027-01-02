# Decision: All AI code lives in one published crate, sc-ai, on sc-invoke, sc-storage and sc-command

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers
**Decision Date:** 2026-12-31

---

## ADR-AI-0001: All AI code lives in one published crate, sc-ai, on sc-invoke, sc-storage and sc-command

**Status:** Proposed

### Context

The AI extension needs session storage, sc-command operations, backend adapters, launch of a Codex child process and an SSE route. Rand ruled that AI is an optional addition generated only when selected, and that leaving it out must add nothing significant to the generated product (ANC-016, ANC-001). The forces are: the code must be absent from apps generated without ai; it must reuse the runtime's storage writer, operation surface and process launcher rather than build its own; and an earlier design kept a `server` default feature inside sc-ai to gate the daemon parts (D7.7). The Ollama adapter talks to Ollama over HTTP and needs an HTTP client, while the earlier rule "no HTTP dep in sc-ai" (D17) left open whether that client is allowed (D43).

### Decision

All AI code lives in one published crate, `sc-ai` (ANC-019). Its normal dependency edges into the workspace are `sc-invoke` (child launch and env, ANC-010, ANC-018), `sc-storage` (sessions, runs, events and approvals, ANC-012) and `sc-command` (operations, ANC-003); the boundary manifests of those three crates list `sc-ai` as an allowed dependent (D8 C-2). `sc-ai` has no `server` feature (D8 B-7): an app generated without ai has no `sc-ai` dependency at all.

`sc-ai` has an optional Cargo feature, `ollama`, which is off by default. The `reqwest` HTTP client dependency and the Ollama adapter are compiled only when `ollama` is enabled. `sc-ai` depends on no HTTP server stack (`axum`, routes) under any feature. The generated template enables `ollama` when the AI option is selected (D43).

### Rationale

One crate keeps the optional addition one dependency line the template adds or omits, and reusing the three existing crates keeps one writer, one operation surface and one process owner.

### Consequences

**Positive:**

- An app generated without ai has no `sc-ai` in its Cargo.lock (D8 C-3), checkable by generation tests.
- Storage, operations and child launch inherit the existing crates' contract tests and lifecycle.
- A build of `sc-ai` without `ollama` has no `reqwest` in its dependency tree, checkable with `cargo tree`.

**Negative:**

- Every AI piece, including adapters for backends an app does not use, ships in the one crate.
- Changes to sc-invoke, sc-storage or sc-command public APIs now also affect sc-ai.
- The `ollama` feature adds a second build configuration of `sc-ai` to compile and test.

### Alternatives Considered

#### Alternative 1: Keep a `server` default feature in sc-ai

**Description:**

D7.7: gate the daemon parts behind a default `server` feature.

**Pros:**

- Lets a client-only consumer depend on sc-ai types without daemon code.

**Cons:**

- Adds a feature matrix to test.

**Why Rejected:**

D8 B-7 reverses D7.7: an app generated without ai has no sc-ai dependency at all, so the feature gates nothing.

#### Alternative 2: Spread AI code across existing runtime crates

**Description:**

Put AI storage, operations and adapters into the crates they touch.

**Pros:**

- No new crate to publish.

**Cons:**

- Every generated app would carry AI code.

**Why Rejected:**

ANC-016 and ANC-019: AI must add nothing significant when not selected, and all AI code lives in one published crate.

#### Alternative 3: Read "no HTTP dep in sc-ai" as excluding every HTTP client

**Description:**

D17: keep `reqwest` and any other HTTP client out of `sc-ai` entirely.

**Pros:**

- No HTTP client code in any build of `sc-ai`.

**Cons:**

- The Ollama adapter could not reach Ollama from `sc-ai`.

**Why Rejected:**

D43 clarifies D17: the rule means the HTTP server stack (`axum`, routes); the Ollama adapter's `reqwest` client is allowed behind the optional `ollama` feature.
