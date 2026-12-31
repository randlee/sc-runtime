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

The AI extension needs session storage, sc-command operations, backend adapters, launch of a Codex child process and an SSE route. Rand ruled that AI is an optional addition generated only when selected, and that leaving it out must add nothing significant to the generated product (ANC-016, ANC-001). The forces are: the code must be absent from apps generated without ai; it must reuse the runtime's storage writer, operation surface and process launcher rather than build its own; and an earlier design kept a `server` default feature inside sc-ai to gate the daemon parts (D7.7).

### Decision

All AI code lives in one published crate, `sc-ai` (ANC-019). Its normal dependency edges into the workspace are `sc-invoke` (child launch and env, ANC-010, ANC-018), `sc-storage` (sessions, runs, events and approvals, ANC-012) and `sc-command` (operations, ANC-003); the boundary manifests of those three crates list `sc-ai` as an allowed dependent (D8 C-2). `sc-ai` has no `server` feature (D8 B-7): an app generated without ai has no `sc-ai` dependency at all.

### Rationale

One crate keeps the optional addition one dependency line the template adds or omits, and reusing the three existing crates keeps one writer, one operation surface and one process owner.

### Consequences

**Positive:**

- An app generated without ai has no `sc-ai` in its Cargo.lock (D8 C-3), checkable by generation tests.
- Storage, operations and child launch inherit the existing crates' contract tests and lifecycle.

**Negative:**

- Every AI piece, including adapters for backends an app does not use, ships in the one crate.
- Changes to sc-invoke, sc-storage or sc-command public APIs now also affect sc-ai.

### Alternatives Considered

#### Alternative 1: Keep a `server` default feature in sc-ai

**Description:**

D7.7: gate the daemon parts behind a default `server` feature.

**Pros:**

- L
- e
- t
- s
-  
- a
-  
- c
- l
- i
- e
- n
- t
- -
- o
- n
- l
- y
-  
- c
- o
- n
- s
- u
- m
- e
- r
-  
- d
- e
- p
- e
- n
- d
-  
- o
- n
-  
- s
- c
- -
- a
- i
-  
- t
- y
- p
- e
- s
-  
- w
- i
- t
- h
- o
- u
- t
-  
- d
- a
- e
- m
- o
- n
-  
- c
- o
- d
- e
- .

**Cons:**

- A
- d
- d
- s
-  
- a
-  
- f
- e
- a
- t
- u
- r
- e
-  
- m
- a
- t
- r
- i
- x
-  
- t
- o
-  
- t
- e
- s
- t
- .

**Why Rejected:**

D8 B-7 reverses D7.7: an app generated without ai has no sc-ai dependency at all, so the feature gates nothing.

#### Alternative 2: Spread AI code across existing runtime crates

**Description:**

Put AI storage, operations and adapters into the crates they touch.

**Pros:**

- N
- o
-  
- n
- e
- w
-  
- c
- r
- a
- t
- e
-  
- t
- o
-  
- p
- u
- b
- l
- i
- s
- h
- .

**Cons:**

- E
- v
- e
- r
- y
-  
- g
- e
- n
- e
- r
- a
- t
- e
- d
-  
- a
- p
- p
-  
- w
- o
- u
- l
- d
-  
- c
- a
- r
- r
- y
-  
- A
- I
-  
- c
- o
- d
- e
- .

**Why Rejected:**

ANC-016 and ANC-019: AI must add nothing significant when not selected, and all AI code lives in one published crate.
