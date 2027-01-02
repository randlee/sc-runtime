# Product requirements: sc-runtime AI extension

**Status:** Draft for review
**Release target:** First developer prototype
**Prototype availability:** Planned. There is no runnable build or review URL yet.
**Repository baseline:** sc-runtime develop at a878eec

Revised 2026-12-30 after a review by pyr (PRD owner's representative) against
[sc-runtime-prd.md](sc-runtime-prd.md), with Rand's rulings: AI is an optional
addition generated only when selected; environment variables and command-line
arguments are supported, and none is mandatory.

## 1. Problem and outcome

An app generated with sc-runtime can already host a Vue web UI and route
requests through a Rust daemon. A developer who wants to add AI still has to
assemble a chat control and connect it to a model or agent. They also have to
define what happens when a user reloads, stops a run or must approve a tool
action. These behaviors should be reusable across generated apps.

In the first prototype, a reviewer opens one chat panel in a generated web app
and tries two kinds of work:

- **Ollama:** a local, multi-turn conversation.
- **Codex:** coding work in a designated repository, with tool activity and a
  decision the reviewer makes from the transcript.

The panel keeps the transcript and recovers live state across browser reloads.

**Product decision for this release:** AI is an optional addition chosen at
generation time.

- **When AI is selected,** the generator adds the `sc-ai` crate, the chat
  operations and the chat panel.
- **When AI is not selected,** the generated app contains no AI code,
  dependencies, UI packages or configuration. At most it contains the few
  shared traits, enums and structs named in section 7, which live in
  sc-runtime's published crates.
- **Backends:** Ollama and Codex work through the same panel, with controls
  based on each backend's capabilities.
- **Foundation:** the feature builds on the existing Vue/Vite template and
  daemon route composition.

## 2. Users and jobs

| User | Job | Successful result |
|---|---|---|
| Developer building an app with sc-runtime | Add AI to an existing web surface and choose which backend profiles to offer. | Select the AI option at generation, then configure profiles in the daemon. The existing app shell mounts the chat with one session client. |
| Developer using the generated app | Ask a local model a question, then follow up in the same conversation. | See output as it arrives and reopen the conversation later. |
| Developer using Codex in the generated app | Ask Codex to inspect an approved workspace, see what it is doing, and decide whether a proposed action can proceed. | Confirm the workspace, see useful tool output, make the decision and see the resulting run state. |
| Reviewer | Evaluate the chat control and run lifecycle without depending on model availability or output timing. | Run a deterministic local fixture that drives the same session operations as the live adapters, then verify each live backend separately. |

## 3. Scope and defaults

| Release | Scope |
|---|---|
| Prototype required | AI selected in one generated web + SQLite fixture. Nuxt UI chat panel. Session list and profile selector. Streaming text, tool activity, inline one-time approval, Stop, durable transcripts, refresh and reconnect. One live Ollama profile and one live Codex profile. A deterministic fixture mode for reviewing the UX and failure cases. |
| Follow-on options | Cloud model APIs, a Claude Agent SDK worker, local endpoints besides Ollama, live steering, an explicit next-turn queue, attachment and artifact workflows, session deletion and retention controls, desktop and MCP-app surfaces. |
| Outside the prototype | Hosted multi-user access, live migration between backends, arbitrary shell or backend configuration from the browser, and attaching to independently launched terminal or ATM sessions. |

The prototype defaults are:

- a local loopback web application with one local user;
- one configured Codex workspace;
- one active run per session, and one active run across the Codex profile;
- a new session to change a conversation's profile or workspace.

The host loads typed backend profiles through sc-config. A profile may set:

- the executable;
- extra command-line arguments;
- environment variables for the child process;
- the approved workspace;
- provider settings.

Every one of these is optional; a profile with none of them uses the backend's
own defaults. The browser selects configured profile IDs only.

## 4. Reviewer journeys

### Local model chat

1. Open the generated app, choose New chat and select the Ollama profile. The
   profile shows the configured model name.
2. Send a prompt containing a detail that a follow-up can refer to. The user
   message appears once, and the assistant response starts rendering as text
   arrives.
3. Send a follow-up asking for that detail. The extension sends the completed
   history and the current message as model input.
4. Request a longer answer and press Stop. The partial answer is kept and
   shown as interrupted.
5. Reload and reopen the session. Completed and interrupted messages remain
   visible. An interrupted answer is excluded from later model context.

### Codex workspace session

1. Start a Codex chat and check the displayed workspace before sending. Use a
   dedicated, disposable fixture repository for live testing.
2. Ask Codex to inspect the fixture. An expandable tool card shows the
   operation, its status and bounded output.
3. When the configured harness asks for approval, the transcript shows its
   supported one-time choices. The card shows the proposed action and target.
   Use the deterministic fixture to reach this state reliably during review.
4. Reload while the approval is pending. The same card is available after
   reconnecting. Choose an answer. The UI distinguishes a submitted decision
   from a resolved prompt.
5. Continue the conversation in the same session. On a separate run, press
   Stop and observe the difference between a stop request and a
   backend-confirmed terminal state.

### Connection loss and restart

- **Browser disconnect:** disconnect during a response and resume with no
  missing or duplicate text. Connection state is kept separate from run state.
- **Daemon restart:** the last committed transcript is restored, and
  unresolved work is identified explicitly.
- **Unknown outcome:** a run whose outcome is unknown blocks further turns in
  that session until it is reconciled. The user can still read the transcript
  and start a separate session where profile capacity permits.

## 5. User experience requirements

| Area | Requirement |
|---|---|
| Layout | Use the generated Vue app shell. The transcript takes the main viewport, with a compact header for session, backend and workspace and a composer at the bottom. Prior sessions stay reachable without losing the current transcript. On a narrow window, the session list may open separately. |
| Composer | A multiline input with a clear send action. Enter sends, Shift+Enter inserts a line break, and composing with an IME never sends prematurely. Unsent text is kept through recoverable submission errors and while a run is busy. The UI shows why Send is disabled. |
| Transcript | Render streamed text and Markdown with readable code blocks. Tool calls are collapsed by default, with visible status and inspectable details. Clipped output is shown as truncated. Assistant text already received is kept when a run stops or fails. |
| Scroll | Follow output while the reader is at the latest message. If they scroll up, keep their reading position and show **Jump to latest**. Keyboard focus stays stable as content streams. |
| Run controls | Show the service and run states: connecting, running, awaiting approval, stopping, interrupted, failed and outcome unknown. Allow Stop for the exact active run when the backend supports it. A disconnected browser is never labeled as an interrupted run. |
| Approval card | Show the action, its target or path, and the available one-time choices. A pending submission blocks duplicate clicks. A stale or cleared prompt is read-only, with its resolution shown. Background streaming never takes focus from the composer or a decision button. |
| Backend failures | Distinguish an unavailable backend, a missing local model, missing or unauthenticated Codex, an inadmissible workspace and an ambiguous run outcome, when the service can identify them. sc-ai declares these failures with `error_codes!`, for example `AI.BACKEND_UNAVAILABLE`, `AI.MODEL_MISSING`, `AI.CODEX_UNAUTHENTICATED`, `AI.WORKSPACE_REFUSED` and `AI.OUTCOME_UNKNOWN`. Failures reach the browser as `sc-error/1` documents, and each code's hint is the next action the UI shows. Raw diagnostics stay in the daemon. |
| Accessibility | Controls are keyboard-operable, with visible focus and accessible names. Announce state changes and approval availability without reading every streamed token. Verify narrow desktop and mobile-width layouts. |

## 6. Functional requirements and release tests

All entries below are required for the prototype review. Automated tests cover
the deterministic behavior. Live smoke runs prove the integration with the
recorded backend versions.

| ID | Requirement | Acceptance evidence |
|---|---|---|
| AI-01 | AI is a generation-time option. | Generate the fixture without AI and verify it has no `sc-ai` dependency, no AI operations or routes, no chat UI package or Nuxt UI in its lock files, and no AI configuration keys. The only additions allowed are the shared types named in section 7. Generate it with AI and verify that the daemon serves the chat operations and panel. Record the tested Nuxt UI version. |
| AI-02 | Discover profiles, and keep each session bound to its selected backend and workspace. | Create both session types, reload and reopen each. Send a raw path or an unconfigured backend in a browser request and verify it is rejected. |
| AI-03 | Session commands (create, send, stop, decide) are sc-command operations, available on HTTP, CLI and MCP. Accepted user input is persisted before backend dispatch, and turns within a session are serialized. | Drop the accepted HTTP response and resubmit with the same request ID: verify one user message and one dispatch. Reuse that ID with a different payload: verify a conflict. Send a different message while a run is active: verify a conflict, with the draft kept. Repeat the request-ID test through the CLI operation. |
| AI-04 | Stream Ollama text and keep completed conversation context. | A deterministic adapter fixture verifies multiple chunks, input records split across reads, unexpected EOF and completion. A live Ollama smoke run verifies successive turns, and that a partial response is kept after Stop. |
| AI-05 | Render Codex text and tool activity, and continue through the same native thread. | A live run in the fixture workspace produces visible tool activity. A later turn resumes the same native history. The browser sees a stable extension session ID. |
| AI-06 | Resolve Codex approvals through the matching native request. | The fixture exercises approve, decline, stale decisions, a refresh while pending, and two tabs responding at once. A live smoke run verifies one native approval under the configured policy. The UI shows an acknowledged resolution or explicit uncertainty. |
| AI-07 | Stop acts on the active run and keeps its transcript. | Verify repeated Stop, and Stop racing with completion. For Codex, wait for the backend's terminal result. For Ollama, record the interruption of the extension's local stream, and record separately whether the tested server stops inference on disconnect. |
| AI-08 | Reconnect restores the same run and its pending approvals. | Close the SSE connection during text output, and again with an approval pending. Verify replayed text appears exactly once and in order. Reopen the session in a fresh tab and compare its transcript with the original. |
| AI-09 | Recover persisted state after a daemon or child failure. | In controlled fixture scenarios, terminate the Codex child and restart the daemon. Verify that the transcript is recovered and that ambiguous work shows an explicit unknown outcome. Verify that no message or decision is dispatched again automatically. |
| AI-10 | The Codex child runs through `sc-invoke`, which owns launch, deadline, cancellation and reaping. Clean shutdown closes streaming connections. | Shut down during an idle stream and during active work. Verify that readers close, that `sc-invoke` reaps the child within its grace period, and that the saved transcript is readable after restart. |
| AI-11 | Keep the panel usable while streaming and under degraded conditions. | Playwright checks keyboard paths, stable focus, scroll position while reading older messages, Jump to latest, useful errors and a narrow viewport. |
| AI-12 | Sessions, runs, events and approvals are stored through `sc-storage`. Each event and its projection commit in one transaction on the existing writer, using `retry_conflict`. | Run the storage contract tests. On SQLite, verify atomic admission, concurrent decisions, duplicate-command handling and replay. Measure the p99 of the app's own writes while text is streaming and keep it within a set limit of the idle p99. Set that limit before the first run. |
| AI-13 | A profile may add environment variables and command-line arguments for the child, from sc-config or from host CLI overrides. None is required. | With a fake child, verify that a profile with no settings launches with the backend's defaults. Verify that configured arguments arrive at their exact positions, that named variables are passed through, that overrides win, and that values marked secret are redacted from logs and errors. |

## 7. System contract for product review

The technical design document specifies the Rust types and wire data. The
product depends on these boundaries.

| Area | Contract |
|---|---|
| Rust adapters | `AiAdapter::open` binds a logical session and returns its capabilities and an `AiSessionHandle`. The handle starts and interrupts runs, resolves supported approvals and closes resources. A typed event sink reports progress separately from command acknowledgements. |
| Session and events | A session snapshot contains recent messages, runs, pending approvals, capabilities and the last committed sequence number. Events carry a version, public session and run IDs, a sequence number, a timestamp, a type and typed data. Native IDs and raw protocol payloads stay private to the daemon. |
| Commands and replay | Commands are sc-command operations. A same-origin SSE route replays committed events after a cursor; it is the only HTTP-specific addition. The Vue store consumes this contract and renders Nuxt UI message parts locally. |
| Storage | Uses `sc-storage` on the runtime's existing writer: one transaction per domain commit, with streamed text deltas batched before they are queued. Nothing in the design ties it to SQLite. |
| Launch settings | The host loads typed profiles through sc-config and passes the resolved settings to `sc-ai`. It keeps host configuration overrides, backend arguments, child environment variables and native thread or turn options distinct. Every setting is optional. |
| Child processes | The Codex child runs through `sc-invoke`. `sc-ai` adds only the app-server protocol. |
| Ollama | The adapter sends completed history and the current message to the native chat endpoint. The extension owns the visible conversation and decides which history is replayed. |
| Codex | The extension owns the UI record. App-server owns the native coding session, its tool loop and its approval requests. The adapter forwards explicit decisions and interruptions to the matching native request or turn. |
| UI package | The reusable panel ships as a separate entry point of `@synaptic-canvas/runtime-ui`, or as its own package, and is imported only when AI is selected. Nuxt UI is a dependency of that entry point alone. |
| Shared types | Only these exist when AI is not selected: the adapter traits and the session, event and capability types that a later desktop or MCP surface also needs. Everything else lives in `sc-ai`. |
| Security | Command and SSE routes reject requests whose `Origin` or `Host` is not the app's own origin. A decision needs a per-session token issued with the session snapshot. |

The generated fixture must work with a daemon-served static bundle. The source
review identified three integration checks for the first build:

- Nuxt UI works with the Vue/Vite build used by the template.
- The daemon's timeout and drain behavior works for SSE.
- The existing writer can commit events and projections together without a
  second writer.

## 8. Implementation and review delivery

| Milestone | Output | Exit check |
|---|---|---|
| 1. Fixture and control | A generated web/SQLite fixture with AI selected, the test adapter and a documented build. | A reviewer can open the panel served by the local daemon and try streaming, Stop and an approval in fixture mode. |
| 2. Session service and Ollama | Durable sessions, run admission, SSE replay and a real local model profile. | Local chat, follow-up, Stop and reload pass on both the deterministic and live paths. |
| 3. Codex app-server | The process adapter on `sc-invoke`, native thread binding, tool cards, approvals and interruption. | Codex protocol fixtures and the real workspace smoke scenario pass. |
| 4. Review package | One local launch procedure, sample configuration, the fixture repository, exact tested versions, a review script and test evidence. | A fresh checkout can reproduce the fixture demo. A live launch reports missing prerequisites without preventing fixture review. |

**Planned access:** a reviewer checks out the implementation branch, runs the
documented fixture launch command, and opens the loopback URL the daemon
prints.

- **Fixture review:** needs no model download or provider credentials, and
  takes about ten minutes, not counting build and setup.
- **Live pass:** additionally needs a reachable Ollama endpoint with an
  installed model, a compatible authenticated Codex installation and an
  approved workspace.

The branch, command and URL will be recorded once the prototype works.

**Release evidence:** attach the exact tested app, browser, Nuxt UI, Ollama and
Codex versions to the review report; manifests declare minimum versions only.
Mark each release test pass, fail or unverified, and keep fixture results
separate from live results. Record stop-to-terminal time for both live
backends, which AI-07 needs.

## 9. Decisions for review

| Decision | Proposed default | Why it matters |
|---|---|---|
| Initial distribution | The AI option is available in the generator. The prototype is proven on one generated fixture before the option is offered to consumers, and the upgrade guide covers adding it to an existing app. | Proves the integration before consumers rely on it, while keeping a path for them to adopt it. |
| Prototype access | Local fixture plus live profiles on the developer's machine. | Supports repeatable review, and lets Codex and Ollama use the local workspace and model runtime. |
| Conversation history | Keep prototype transcripts, including partial output, in the app's database. A new session starts with fresh context. | Lets reviewers verify recovery with a predictable history policy. Deletion and retention need agreement before wider use. |
| Codex approval scope | Offer one-time choices for supported command and file-change prompts. | Keeps approval semantics inspectable while the adapter and UI are validated. |
| Next backend after prototype | Choose between a cloud model API and a Claude Agent SDK worker after both live paths pass. | Each exercises a different existing seam. The next backend should follow the first app use case. |

## Sources

- sc-runtime repository baseline
- Companion technical design, `sc-runtime-ai-extension-design.md`
- Nuxt UI ChatMessages and ChatPromptSubmit
- sc-config 0.9.0
- Ollama chat API and streaming format
- Codex App Server protocol
