import {
  defineComponent,
  h,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  useId,
  type PropType,
} from "vue";
import UApp from "@nuxt/ui/components/App.vue";
import UButton from "@nuxt/ui/components/Button.vue";
import UCard from "@nuxt/ui/components/Card.vue";
import USelect from "@nuxt/ui/components/Select.vue";
import UTextarea from "@nuxt/ui/components/Textarea.vue";
import type { AppClient, ScError } from "../client.js";
import type {
  AiApproval,
  AiDecision,
  AiEvent,
  AiProfile,
  AiSessionSnapshot,
} from "./types.js";

export interface AiPanelProps {
  client: AppClient;
  baseUrl?: string;
}

type Envelope<T> = { ok: true; data: T } | { ok: false; error: ScError };

class PanelError extends Error {
  constructor(
    message: string,
    readonly hints: string[],
  ) {
    super(message);
  }
}

type TimelineEntry =
  | {
      kind: "message";
      seq: number;
      role: "user" | "assistant";
      text: string;
      runId: number | null;
    }
  | {
      kind: "activity";
      seq: number;
      toolId: number;
      name: string;
      detail: string;
      state: string;
    }
  | { kind: "state"; seq: number; runId: number | null; text: string };

const STORAGE_KEY = "sc-runtime-ui:ai-session";
const EVENT_VERSION = 1;

function isSnapshot(value: unknown): value is AiSessionSnapshot {
  if (typeof value !== "object" || value === null) return false;
  const snapshot = value as Partial<AiSessionSnapshot>;
  return (
    typeof snapshot.session_id === "number" &&
    typeof snapshot.profile === "string" &&
    typeof snapshot.decision_token === "string" &&
    Array.isArray(snapshot.runs) &&
    Array.isArray(snapshot.pending_approvals)
  );
}

function isEvent(value: unknown): value is AiEvent {
  if (typeof value !== "object" || value === null) return false;
  const event = value as Partial<AiEvent>;
  return (
    event.version === EVENT_VERSION &&
    typeof event.session_id === "number" &&
    typeof event.seq === "number" &&
    typeof event.kind === "string"
  );
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function approvalLabel(state: AiApproval["state"]): string {
  switch (state) {
    case "approved":
      return "acknowledged";
    case "expired":
      return "Expired";
    case "unknown":
      return "Unknown";
    default:
      return state;
  }
}

function active(snapshot: AiSessionSnapshot | null): boolean {
  return (
    snapshot?.runs.some(
      (run) => run.state === "accepted" || run.state === "running",
    ) ?? false
  );
}

function sessionStorageKey(baseUrl: string): string {
  return `${STORAGE_KEY}:${baseUrl}`;
}

export const AiPanel = defineComponent({
  name: "ScRuntimeAiPanel",
  props: {
    client: { type: Object as PropType<AppClient>, required: true },
    baseUrl: { type: String, default: "" },
  },
  setup(props) {
    const portalTargetId = `sc-ai-portals-${useId()}`;
    const profiles = ref<AiProfile[]>([]);
    const selectedProfile = ref("");
    const session = ref<AiSessionSnapshot | null>(null);
    const timeline = ref<TimelineEntry[]>([]);
    const approvals = ref<AiApproval[]>([]);
    const draft = ref("");
    const composing = ref(false);
    const busy = ref(false);
    const error = ref("");
    const errorHints = ref<string[]>([]);
    const streamState = ref<"connecting" | "connected" | "disconnected">(
      "connecting",
    );
    const jumpVisible = ref(false);
    const transcript = ref<HTMLElement | null>(null);
    let lastSeq = 0;
    let source: EventSource | null = null;
    let disposed = false;

    const storageKey = sessionStorageKey(props.baseUrl);

    function clearError(): void {
      error.value = "";
      errorHints.value = [];
    }

    function setError(cause: unknown): void {
      error.value = errorText(cause);
      errorHints.value = cause instanceof PanelError ? cause.hints : [];
    }

    function announcement(): string {
      const run = session.value?.runs.at(-1);
      const runState = run?.state ?? streamState.value;
      const available = approvals.value.filter(
        (approval) => approval.state === "pending",
      ).length;
      return `${runState}. ${available} approval${available === 1 ? "" : "s"} available.`;
    }

    function storeSession(snapshot: AiSessionSnapshot | null): void {
      if (snapshot === null) {
        sessionStorage.removeItem(storageKey);
      } else {
        sessionStorage.setItem(storageKey, JSON.stringify(snapshot));
      }
    }

    function persistSession(): void {
      if (session.value === null) return;
      session.value.last_seq = lastSeq;
      session.value.pending_approvals = [...approvals.value];
      storeSession(session.value);
    }

    async function call<T>(op: string, input: unknown): Promise<T> {
      const result = (await props.client.call<unknown, T>(
        op,
        input,
      )) as Envelope<T>;
      if (!result.ok)
        throw new PanelError(result.error.message, result.error.hints);
      return result.data;
    }

    function append(entry: TimelineEntry): void {
      const atBottom =
        transcript.value === null ||
        transcript.value.scrollHeight -
          transcript.value.scrollTop -
          transcript.value.clientHeight <
          40;
      const previous = timeline.value.at(-1);
      if (
        entry.kind === "message" &&
        entry.role === "assistant" &&
        previous?.kind === "message" &&
        previous.role === "assistant" &&
        previous.runId === entry.runId
      ) {
        previous.text += entry.text;
      } else {
        timeline.value.push(entry);
      }
      void nextTick(() => {
        if (atBottom && transcript.value !== null) {
          transcript.value.scrollTop = transcript.value.scrollHeight;
        } else {
          jumpVisible.value = true;
        }
      });
    }

    function applyEvent(event: AiEvent): void {
      if (
        session.value === null ||
        event.session_id !== session.value.session_id ||
        event.seq <= lastSeq
      )
        return;
      lastSeq = event.seq;
      const data = event.data ?? {};
      switch (event.kind) {
        case "user_message":
          append({
            kind: "message",
            seq: event.seq,
            role: "user",
            text: String(data.text ?? ""),
            runId: event.run_id,
          });
          break;
        case "run_started":
          if (event.run_id !== null) {
            const run = session.value.runs.find(
              (item) => item.id === event.run_id,
            );
            if (run === undefined)
              session.value.runs.push({ id: event.run_id, state: "running" });
            else run.state = "running";
          }
          append({
            kind: "state",
            seq: event.seq,
            runId: event.run_id,
            text: "Response started",
          });
          break;
        case "text_delta":
          append({
            kind: "message",
            seq: event.seq,
            role: "assistant",
            text: String(data.text ?? ""),
            runId: event.run_id,
          });
          break;
        case "tool_started":
          append({
            kind: "activity",
            seq: event.seq,
            toolId: Number(data.tool_id),
            name: String(data.name ?? "Tool"),
            detail: String(data.input ?? ""),
            state: "Running",
          });
          break;
        case "tool_finished": {
          const toolId = Number(data.tool_id);
          const activity = [...timeline.value]
            .reverse()
            .find(
              (entry) => entry.kind === "activity" && entry.toolId === toolId,
            );
          if (activity?.kind === "activity")
            activity.state = data.ok === true ? "Completed" : "Failed";
          break;
        }
        case "approval_requested": {
          const approvalId = Number(data.approval_id);
          if (!approvals.value.some((approval) => approval.id === approvalId)) {
            approvals.value.push({
              id: approvalId,
              run_id: event.run_id ?? 0,
              kind:
                data.kind === "file_change" || data.kind === "tool"
                  ? data.kind
                  : "command",
              summary: String(data.summary ?? "Approval requested"),
              state: "pending",
            });
          }
          break;
        }
        case "approval_resolved": {
          const approval = approvals.value.find(
            (item) => item.id === Number(data.approval_id),
          );
          if (approval !== undefined)
            approval.state =
              data.decision === "approve" ? "approved" : "declined";
          break;
        }
        case "run_finished":
          if (event.run_id !== null) {
            const run = session.value.runs.find(
              (item) => item.id === event.run_id,
            );
            if (run !== undefined)
              run.state = String(
                data.state ?? "completed",
              ) as AiSessionSnapshot["runs"][number]["state"];
            if ((data.state ?? "completed") !== "completed") {
              for (const approval of approvals.value) {
                if (
                  approval.run_id === event.run_id &&
                  approval.state === "pending"
                )
                  approval.state = "expired";
              }
            }
          }
          append({
            kind: "state",
            seq: event.seq,
            runId: event.run_id,
            text: `Response ${String(data.state ?? "finished")}`,
          });
          break;
        case "outcome_unknown":
          if (event.run_id !== null) {
            const run = session.value.runs.find(
              (item) => item.id === event.run_id,
            );
            if (run !== undefined) run.state = "unknown";
            for (const approval of approvals.value) {
              if (
                approval.run_id === event.run_id &&
                approval.state === "pending"
              )
                approval.state = "unknown";
            }
          }
          append({
            kind: "state",
            seq: event.seq,
            runId: event.run_id,
            text: "Response outcome is unknown",
          });
          break;
      }
      persistSession();
    }

    function eventUrl(): string {
      if (session.value === null) throw new Error("No AI session is selected");
      const base = props.baseUrl.replace(/\/$/, "");
      const url = `${base}/ai/sessions/${encodeURIComponent(String(session.value.session_id))}/events`;
      return `${url}?cursor=${lastSeq}`;
    }

    function openStream(): void {
      if (session.value === null || disposed) return;
      source?.close();
      streamState.value = "connecting";
      source = new EventSource(eventUrl());
      source.onopen = () => {
        streamState.value = "connected";
      };
      source.addEventListener("ai.event", (message) => {
        try {
          const payload: unknown = JSON.parse(
            (message as MessageEvent<string>).data,
          );
          if (!isEvent(payload)) throw new Error("Invalid AI event frame");
          applyEvent(payload);
        } catch (cause) {
          setError(cause);
          streamState.value = "disconnected";
          source?.close();
        }
      });
      source.onerror = () => {
        streamState.value = "disconnected";
      };
    }

    async function connect(): Promise<void> {
      try {
        clearError();
        openStream();
      } catch (cause) {
        setError(cause);
        streamState.value = "disconnected";
      }
    }

    async function load(): Promise<void> {
      try {
        await import("./panel.css");
        profiles.value = await call<AiProfile[]>("ai.profiles", null);
        selectedProfile.value = profiles.value[0]?.id ?? "";
        let stored: unknown = null;
        try {
          stored = JSON.parse(sessionStorage.getItem(storageKey) ?? "null");
        } catch {
          storeSession(null);
        }
        if (isSnapshot(stored)) {
          session.value = stored;
          approvals.value = [...stored.pending_approvals];
          await connect();
        } else if (stored !== null) {
          storeSession(null);
        } else {
          streamState.value = "disconnected";
        }
      } catch (cause) {
        setError(cause);
        streamState.value = "disconnected";
      }
    }

    async function createSession(): Promise<void> {
      if (selectedProfile.value === "" || busy.value) return;
      busy.value = true;
      clearError();
      try {
        source?.close();
        session.value = await call<AiSessionSnapshot>("ai.create", {
          request_id: crypto.randomUUID(),
          profile: selectedProfile.value,
          title: null,
        });
        lastSeq = 0;
        timeline.value = [];
        approvals.value = [...session.value.pending_approvals];
        storeSession(session.value);
        await connect();
        await nextTick();
        document.querySelector<HTMLElement>(".sc-ai-panel textarea")?.focus();
      } catch (cause) {
        setError(cause);
      } finally {
        busy.value = false;
      }
    }

    async function send(): Promise<void> {
      if (
        session.value === null ||
        draft.value.trim() === "" ||
        composing.value ||
        active(session.value) ||
        busy.value
      )
        return;
      busy.value = true;
      clearError();
      try {
        const result = await call<{ run_id: number }>("ai.send", {
          request_id: crypto.randomUUID(),
          session_id: session.value.session_id,
          text: draft.value,
        });
        const existing = session.value.runs.find(
          (run) => run.id === result.run_id,
        );
        if (existing === undefined) {
          session.value.runs.push({ id: result.run_id, state: "accepted" });
        } else {
          existing.state = "accepted";
        }
        storeSession(session.value);
        draft.value = "";
        await connect();
      } catch (cause) {
        setError(cause);
      } finally {
        busy.value = false;
      }
    }

    async function stop(): Promise<void> {
      if (session.value === null || busy.value) return;
      busy.value = true;
      clearError();
      try {
        const result = await call<{
          run_id: number | null;
          state: AiSessionSnapshot["runs"][number]["state"] | null;
        }>("ai.stop", { session_id: session.value.session_id });
        if (result.run_id !== null && result.state !== null) {
          const run = session.value.runs.find(
            (item) => item.id === result.run_id,
          );
          if (run !== undefined) run.state = result.state;
        }
        storeSession(session.value);
        await connect();
      } catch (cause) {
        setError(cause);
      } finally {
        busy.value = false;
      }
    }

    async function decide(
      approval: AiApproval,
      decision: AiDecision,
    ): Promise<void> {
      if (session.value === null || approval.state !== "pending" || busy.value)
        return;
      busy.value = true;
      clearError();
      try {
        const result = await call<{ state: AiApproval["state"] }>("ai.decide", {
          session_id: session.value.session_id,
          approval_id: approval.id,
          decision_token: session.value.decision_token,
          decision,
        });
        approval.state = result.state;
        persistSession();
      } catch (cause) {
        setError(cause);
      } finally {
        busy.value = false;
      }
    }

    function handleKeydown(event: KeyboardEvent): void {
      if (
        event.key === "Enter" &&
        !event.shiftKey &&
        !event.isComposing &&
        event.keyCode !== 229
      ) {
        event.preventDefault();
        void send();
      }
    }

    function onScroll(): void {
      if (transcript.value === null) return;
      jumpVisible.value =
        transcript.value.scrollHeight -
          transcript.value.scrollTop -
          transcript.value.clientHeight >=
        40;
    }

    function jumpLatest(): void {
      if (transcript.value !== null)
        transcript.value.scrollTop = transcript.value.scrollHeight;
      jumpVisible.value = false;
    }

    onMounted(() => void load());
    onBeforeUnmount(() => {
      disposed = true;
      source?.close();
    });

    return () => {
      const current = session.value;
      const isActive = active(current);
      const profileItems = profiles.value.map((profile) => ({
        label: `${profile.id} (${profile.backend})`,
        value: profile.id,
      }));
      return h(
        UApp,
        { portal: `#${portalTargetId}` },
        {
          default: () =>
            h("section", { class: "sc-ai-panel", "aria-label": "AI chat" }, [
              h("header", { class: "sc-ai-panel__header" }, [
                h("div", [
                  h("h2", { class: "text-lg font-semibold" }, "AI chat"),
                  h(
                    "p",
                    { "data-testid": "stream-state" },
                    current === null
                      ? "No session"
                      : streamState.value === "connected"
                        ? `Connected · ${current.backend}`
                        : "Reconnecting",
                  ),
                ]),
                h(
                  UButton,
                  {
                    "aria-label": "Reconnect AI stream",
                    disabled:
                      current === null || streamState.value === "connecting",
                    onClick: () => void connect(),
                  },
                  { default: () => "Reconnect" },
                ),
              ]),
              h(
                "p",
                {
                  "aria-live": "polite",
                  "aria-atomic": "true",
                  class: "sr-only",
                  "data-testid": "panel-announcements",
                },
                announcement(),
              ),
              current === null
                ? h(
                    UCard,
                    { class: "sc-ai-panel__start" },
                    {
                      default: () => [
                        h("label", { for: "sc-ai-profile" }, "Profile"),
                        h(USelect, {
                          id: "sc-ai-profile",
                          "aria-label": "Profile",
                          modelValue: selectedProfile.value,
                          items: profileItems,
                          "onUpdate:modelValue": (value: string) => {
                            selectedProfile.value = value;
                          },
                          disabled: profiles.value.length === 0,
                        }),
                        h(
                          UButton,
                          {
                            "aria-label": "Start conversation",
                            disabled:
                              selectedProfile.value === "" || busy.value,
                            loading: busy.value,
                            onClick: () => void createSession(),
                          },
                          { default: () => "New conversation" },
                        ),
                        profiles.value.length === 0
                          ? h("p", "No configured AI profiles")
                          : null,
                      ],
                    },
                  )
                : h(
                    UCard,
                    { class: "sc-ai-panel__chat" },
                    {
                      default: () => [
                        h("div", { class: "sc-ai-panel__header" }, [
                          h(
                            "p",
                            { "data-testid": "session-context" },
                            `${current.profile} · ${current.backend}${current.workspace ? ` · ${current.workspace}` : ""}`,
                          ),
                          h(
                            UButton,
                            {
                              "aria-label": "New conversation",
                              disabled: busy.value,
                              onClick: () => {
                                source?.close();
                                session.value = null;
                                timeline.value = [];
                                approvals.value = [];
                                storeSession(null);
                              },
                            },
                            { default: () => "New conversation" },
                          ),
                        ]),
                        h(
                          "div",
                          {
                            ref: transcript,
                            class: "sc-ai-panel__transcript",
                            role: "log",
                            "aria-label": "Conversation transcript",
                            "aria-live": "off",
                            onScroll,
                          },
                          timeline.value.map((entry) => {
                            if (entry.kind === "message") {
                              return h(
                                "p",
                                {
                                  key: `${entry.seq}:${entry.role}`,
                                  class: "sc-ai-panel__message",
                                  "data-role": entry.role,
                                },
                                [
                                  h(
                                    "strong",
                                    `${entry.role === "user" ? "You" : current.backend}: `,
                                  ),
                                  entry.text,
                                ],
                              );
                            }
                            if (entry.kind === "activity") {
                              return h(
                                "div",
                                {
                                  key: `${entry.seq}:tool:${entry.toolId}`,
                                  class: "sc-ai-panel__activity",
                                  "data-testid": "tool-activity",
                                },
                                [
                                  h("strong", `${entry.name} · ${entry.state}`),
                                  entry.detail === ""
                                    ? null
                                    : h("pre", entry.detail),
                                ],
                              );
                            }
                            return h(
                              "p",
                              {
                                key: `${entry.seq}:state`,
                                class: "sc-ai-panel__activity",
                              },
                              entry.text,
                            );
                          }),
                        ),
                        jumpVisible.value
                          ? h(
                              UButton,
                              {
                                "aria-label": "Jump to latest",
                                onClick: jumpLatest,
                              },
                              { default: () => "Jump to latest" },
                            )
                          : null,
                        h(
                          "div",
                          {
                            class: "sc-ai-panel__approvals",
                            "aria-label": "Pending approvals",
                          },
                          approvals.value.map((approval) =>
                            h(
                              UCard,
                              {
                                key: approval.id,
                                class: "sc-ai-panel__approval",
                                "data-testid": "approval-card",
                              },
                              {
                                default: () => [
                                  h(
                                    "p",
                                    `${approval.kind === "file_change" ? "File change" : approval.kind === "tool" ? "Tool" : "Command"}: ${approval.summary}`,
                                  ),
                                  h(
                                    "p",
                                    {
                                      "aria-label": `Approval status ${approvalLabel(approval.state)}`,
                                    },
                                    approvalLabel(approval.state),
                                  ),
                                  approval.state === "pending"
                                    ? h(
                                        "div",
                                        {
                                          class:
                                            "sc-ai-panel__approval-actions",
                                        },
                                        [
                                          h(
                                            UButton,
                                            {
                                              "aria-label": "Approve request",
                                              disabled: busy.value,
                                              onClick: () =>
                                                void decide(
                                                  approval,
                                                  "approve",
                                                ),
                                            },
                                            { default: () => "Approve" },
                                          ),
                                          h(
                                            UButton,
                                            {
                                              "aria-label": "Decline request",
                                              color: "neutral",
                                              disabled: busy.value,
                                              onClick: () =>
                                                void decide(
                                                  approval,
                                                  "decline",
                                                ),
                                            },
                                            { default: () => "Decline" },
                                          ),
                                        ],
                                      )
                                    : null,
                                ],
                              },
                            ),
                          ),
                        ),
                        h("div", { class: "sc-ai-panel__compose" }, [
                          h(UTextarea, {
                            "aria-label": "Message",
                            modelValue: draft.value,
                            placeholder: "Write a message",
                            rows: 3,
                            onCompositionstart: () => {
                              composing.value = true;
                            },
                            onCompositionend: () => {
                              composing.value = false;
                            },
                            onKeydown: handleKeydown,
                            "onUpdate:modelValue": (value: string) => {
                              draft.value = value;
                            },
                          }),
                          h("div", { class: "sc-ai-panel__controls" }, [
                            h(
                              UButton,
                              {
                                "aria-label": "Send message",
                                disabled:
                                  draft.value.trim() === "" ||
                                  composing.value ||
                                  isActive ||
                                  busy.value,
                                loading: busy.value,
                                onClick: () => void send(),
                              },
                              { default: () => "Send" },
                            ),
                            isActive &&
                            current.runs.some((run) => run.state === "running")
                              ? h(
                                  UButton,
                                  {
                                    "aria-label": "Stop response",
                                    color: "neutral",
                                    disabled: busy.value,
                                    onClick: () => void stop(),
                                  },
                                  { default: () => "Stop" },
                                )
                              : null,
                          ]),
                        ]),
                      ],
                    },
                  ),
              error.value === ""
                ? null
                : h("div", { class: "sc-ai-panel__error", role: "alert" }, [
                    h("p", error.value),
                    ...errorHints.value.map((hint) =>
                      h("p", { "data-testid": "error-hint", key: hint }, hint),
                    ),
                  ]),
              h("div", { id: portalTargetId, class: "sc-ai-panel__portals" }),
            ]),
        },
      );
    };
  },
});
