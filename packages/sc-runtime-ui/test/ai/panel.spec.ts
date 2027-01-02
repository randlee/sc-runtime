import { expect, test, type Page, type Route } from "@playwright/test";
import { createServer, type ViteDevServer } from "vite";
import ui from "@nuxt/ui/vite";
import vue from "@vitejs/plugin-vue";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";

interface WireEvent {
  session_id: number;
  seq: number;
  run_id: number | null;
  at_ms: number;
  kind: string;
  data?: Record<string, unknown>;
}

interface Snapshot {
  session_id: number;
  profile: string;
  backend: string;
  workspace: string | null;
  title: string | null;
  runs: Array<{ id: number; state: string }>;
  pending_approvals: Array<{
    id: number;
    run_id: number;
    kind: string;
    summary: string;
    state: string;
  }>;
  last_seq: number;
  decision_token: string;
}

interface FixtureState {
  events: WireEvent[];
  snapshot: Snapshot;
  streams: Array<WireEvent[]>;
  streamCursors: number[];
  calls: Array<{ op: string; body: Record<string, unknown> }>;
  entered?: Record<string, () => void>;
  streamGate?: Promise<void>;
  decisionGate?: Promise<void>;
  sendFailure?: boolean;
}

function deferred(): { promise: Promise<void>; release: () => void } {
  let release!: () => void;
  const promise = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { promise, release };
}

let server: ViteDevServer;
let baseUrl: string;

test.beforeAll(async ({ browser }) => {
  server = await createServer({
    configFile: false,
    root: resolve("."),
    plugins: [vue(), ui()],
    optimizeDeps: {
      // The fixture imports this package's freshly rebuilt dist output.
      force: true,
      include: ["@synaptic-canvas/runtime-ui/ai", "vue-router"],
    },
    server: { host: "127.0.0.1", port: 0, strictPort: false },
  });
  await server.listen();
  const localUrl = server.resolvedUrls?.local[0];
  if (localUrl === undefined)
    throw new Error("Vite did not expose a local fixture URL");
  baseUrl = localUrl;

  // Load both dynamic imports in isolation, preserving lazy loading in each test.
  const warmup = await browser.newPage();
  try {
    await warmup.route("**/api/ops/ai.profiles", (route) => reply(route, []));
    await warmup.goto(`${baseUrl}/test/ai/fixture.html`);
    await warmup.getByRole("button", { name: "Open AI panel" }).click();
    const root = warmup.locator("#ai-root");
    await warmup
      .locator("#ai-root:is([data-load-state=ready], [data-load-state=error])")
      .waitFor({ state: "attached" });
    expect(
      await root.getAttribute("data-load-state"),
      (await root.textContent()) ?? "",
    ).toBe("ready");
    await server.environments.client.waitForRequestsIdle();
  } finally {
    await warmup.close();
  }
});

test.afterAll(async () => {
  await server?.close();
});

test("default entry does not load the opt-in AI panel or its UI dependencies", async () => {
  const entry = await readFile(resolve("dist/index.js"), "utf8");
  expect(entry).not.toContain("./ai");
  expect(entry).not.toContain("@nuxt/ui");
  expect(entry).not.toContain("tailwindcss");
  expect(entry).not.toContain("vue-router");
});

function envelope(data: unknown): {
  version: string;
  ok: true;
  data: unknown;
  error: null;
} {
  return { version: "1", ok: true, data, error: null };
}

function storedSnapshot(): Snapshot {
  return {
    session_id: 7,
    profile: "fixture",
    backend: "fixture-backend",
    workspace: "/workspace/demo",
    title: "Demo",
    runs: [],
    pending_approvals: [],
    last_seq: 0,
    decision_token: "decision-token",
  };
}

function frame(event: WireEvent): string {
  return `id: ${event.seq}\nevent: ai.event\ndata: ${JSON.stringify({ ...event, version: 1 })}\n\n`;
}

async function reply(route: Route, data: unknown): Promise<void> {
  await route.fulfill({
    status: 200,
    contentType: "application/json",
    body: JSON.stringify(envelope(data)),
  });
}

async function installRoutes(page: Page, state: FixtureState): Promise<void> {
  await page.route("**/api/ops/**", async (route) => {
    const request = route.request();
    const op = decodeURIComponent(
      new URL(request.url()).pathname.split("/").at(-1) ?? "",
    );
    const body = (request.postDataJSON() ?? {}) as Record<string, unknown>;
    state.calls.push({ op, body });
    state.entered?.[op]?.();
    switch (op) {
      case "ai.profiles":
        await reply(route, [
          {
            id: "fixture",
            backend: "fixture-backend",
            capabilities: { stop: true, approvals: true },
          },
        ]);
        return;
      case "ai.create":
        await reply(route, state.snapshot);
        return;
      case "ai.send": {
        if (state.sendFailure === true) {
          await route.fulfill({
            status: 200,
            contentType: "application/json",
            body: JSON.stringify({
              version: "1",
              ok: false,
              data: null,
              error: {
                schema: "sc-error/1",
                class: "UNAVAILABLE",
                severity: "error",
                code: "CLIENT.UNREACHABLE",
                message: "The AI service could not be reached.",
                details: {},
                hints: ["Check the daemon connection and try again."],
                cause: [],
              },
            }),
          });
          return;
        }
        const runId = 9;
        const firstSeq = state.events.at(-1)?.seq ?? 0;
        state.events.push(
          {
            session_id: 7,
            seq: firstSeq + 1,
            run_id: runId,
            at_ms: 1,
            kind: "user_message",
            data: { text: String(body.text ?? "") },
          },
          {
            session_id: 7,
            seq: firstSeq + 2,
            run_id: runId,
            at_ms: 2,
            kind: "run_started",
          },
          {
            session_id: 7,
            seq: firstSeq + 3,
            run_id: runId,
            at_ms: 3,
            kind: "text_delta",
            data: { text: "Response" },
          },
          {
            session_id: 7,
            seq: firstSeq + 4,
            run_id: runId,
            at_ms: 4,
            kind: "tool_started",
            data: { tool_id: 5, name: "search", input: "query" },
          },
          {
            session_id: 7,
            seq: firstSeq + 5,
            run_id: runId,
            at_ms: 5,
            kind: "tool_finished",
            data: { tool_id: 5, ok: true },
          },
          {
            session_id: 7,
            seq: firstSeq + 6,
            run_id: runId,
            at_ms: 6,
            kind: "approval_requested",
            data: {
              approval_id: 12,
              kind: "command",
              summary: "Run the approved command?",
            },
          },
        );
        await reply(route, {
          run_id: runId,
          accepted_seq: firstSeq + 1,
          replayed: false,
        });
        return;
      }
      case "ai.decide":
        if (state.decisionGate !== undefined) await state.decisionGate;
        await reply(route, {
          approval_id: body.approval_id,
          state: body.decision === "approve" ? "approved" : "declined",
        });
        return;
      case "ai.stop":
        await reply(route, { run_id: 9, state: "interrupted" });
        return;
      default:
        await route.fulfill({ status: 404, body: `unknown operation ${op}` });
    }
  });

  await page.route("**/api/ai/sessions/*/events**", async (route) => {
    const cursor = Number(
      new URL(route.request().url()).searchParams.get("cursor") ?? 0,
    );
    state.streamCursors.push(cursor);
    if (state.streamGate !== undefined) await state.streamGate;
    const scripted = state.streams.shift() ?? [];
    const events = [...state.events, ...scripted].filter(
      (event) => event.seq > cursor,
    );
    const body = `retry: 2147483647\n${events.map(frame).join("")}`;
    await route.fulfill({
      status: 200,
      contentType: "text/event-stream",
      headers: { "cache-control": "no-cache" },
      body,
    });
  });
}

function storedEvent(
  seq: number,
  kind: string,
  data?: Record<string, unknown>,
): WireEvent {
  return { session_id: 7, seq, run_id: 8, at_ms: seq, kind, data };
}

test("opens the AI entry on demand and replays a reconnect without duplicate transcript events", async ({
  page,
}) => {
  const streamResponse = deferred();
  const profilesEntered = deferred();
  const state: FixtureState = {
    events: [
      storedEvent(1, "user_message", { text: "Earlier question" }),
      storedEvent(2, "text_delta", { text: "Earlier answer" }),
    ],
    snapshot: {
      ...storedSnapshot(),
      runs: [{ id: 8, state: "running" }],
      pending_approvals: [
        {
          id: 11,
          run_id: 8,
          kind: "file_change",
          summary: "Restore the pending approval",
          state: "pending",
        },
      ],
    },
    streams: [
      [storedEvent(3, "text_delta", { text: " plus live" })],
      [
        storedEvent(3, "text_delta", { text: " plus live" }),
        storedEvent(4, "tool_started", {
          tool_id: 10,
          name: "inspect",
          input: "file",
        }),
      ],
    ],
    streamCursors: [],
    calls: [],
    entered: { "ai.profiles": profilesEntered.release },
    streamGate: streamResponse.promise,
  };
  await installRoutes(page, state);
  await page.addInitScript(
    (snapshot) =>
      sessionStorage.setItem(
        "sc-runtime-ui:ai-session:/api",
        JSON.stringify(snapshot),
      ),
    state.snapshot,
  );
  await page.goto(`${baseUrl}/test/ai/fixture.html`);

  const computedPageStyles = () =>
    page.evaluate(() => {
      const entries = (element: Element) => {
        const styles = getComputedStyle(element);
        return Array.from(styles, (property) => [
          property,
          styles.getPropertyValue(property),
        ]);
      };
      const html = document.documentElement;
      const rootStyles = getComputedStyle(html);
      return {
        html: entries(html),
        body: entries(document.body),
        outside: entries(document.querySelector("#outside-page")!),
        rootVariables: Array.from(rootStyles)
          .filter((property) => property.startsWith("--"))
          .map((property) => [property, rootStyles.getPropertyValue(property)]),
      };
    });
  const before = await computedPageStyles();
  await page.getByRole("button", { name: "Open AI panel" }).click();
  await expect(page.locator("#ai-root")).toHaveAttribute(
    "data-load-state",
    "ready",
  );
  await expect(page.getByTestId("session-context")).toHaveText(
    "fixture · fixture-backend · /workspace/demo",
  );
  await profilesEntered.promise;
  expect(state.calls.map((call) => call.op)).toContain("ai.profiles");
  streamResponse.release();
  await expect(page.getByText("Earlier question")).toBeVisible();
  await expect(page.getByText("Earlier answer plus live")).toBeVisible();
  await expect(page.getByText("Restore the pending approval")).toBeVisible();
  await expect(page.getByTestId("stream-state")).toHaveText("Reconnecting");
  expect(state.streamCursors).toEqual([0]);
  expect(state.calls.some((call) => call.op === "ai.events_after")).toBe(false);

  const afterOpen = await computedPageStyles();
  expect(afterOpen).toEqual(before);
  await page.locator(".sc-ai-panel").evaluate((panel) => {
    const probe = document.createElement("div");
    probe.className = "shadow-sm";
    probe.setAttribute("data-testid", "shadow-utility-probe");
    panel.append(probe);
  });
  await expect(page.getByTestId("shadow-utility-probe")).toHaveCSS(
    "box-shadow",
    /0px 1px 3px 0px/,
  );
  await expect(page.locator('[aria-live="polite"]')).toHaveCount(1);
  await expect(page.getByRole("log")).toHaveAttribute("aria-live", "off");
  await expect(page.getByTestId("panel-announcements")).toHaveText(
    "running. 1 approval available.",
  );
  await expect(page.getByTestId("panel-announcements")).not.toContainText(
    "Earlier answer",
  );

  await page.getByRole("button", { name: "Reconnect AI stream" }).click();
  await expect(page.getByTestId("tool-activity")).toContainText(
    "inspect · Running",
  );
  await expect(page.getByTestId("tool-activity")).toHaveCount(1);
  expect(state.streamCursors).toEqual([0, 3]);
  expect(state.calls.some((call) => call.op === "ai.events_after")).toBe(false);
  await expect(page.getByText("Earlier question")).toHaveCount(1);
  await expect(page.getByText("Earlier answer plus live")).toHaveCount(1);
  await expect(page.getByText("Earlier answer plus live")).toBeVisible();
  await expect(page.getByRole("log")).toContainText("Earlier answer plus live");
});

test("creates and controls a session with keyboard-safe IME entry and approval actions", async ({
  page,
}) => {
  const stopEntered = deferred();
  const state: FixtureState = {
    events: [],
    snapshot: storedSnapshot(),
    streams: [[], [], []],
    streamCursors: [],
    calls: [],
    entered: { "ai.stop": stopEntered.release },
  };
  await installRoutes(page, state);
  await page.addInitScript(() => sessionStorage.clear());
  await page.goto(`${baseUrl}/test/ai/fixture.html`);
  await page.getByRole("button", { name: "Open AI panel" }).click();
  await page.getByRole("combobox", { name: "Profile" }).click();
  const profileMenu = page.getByRole("listbox");
  await expect(profileMenu).toBeVisible();
  await expect(profileMenu).not.toHaveCSS(
    "background-color",
    "rgba(0, 0, 0, 0)",
  );
  expect(
    await profileMenu.evaluate(
      (element) => element.closest(".sc-ai-panel") !== null,
    ),
  ).toBe(true);
  await profileMenu.getByRole("option", { name: /fixture/ }).click();
  await page.getByRole("button", { name: "Start conversation" }).click();
  const message = page.getByRole("textbox", { name: "Message" });
  await expect(message).toBeFocused();

  await message.fill("hello from keyboard");
  await message.evaluate((element) =>
    element.dispatchEvent(
      new CompositionEvent("compositionstart", { bubbles: true }),
    ),
  );
  await message.press("Enter");
  expect(state.calls.filter((call) => call.op === "ai.send")).toHaveLength(0);
  await message.evaluate((element) =>
    element.dispatchEvent(
      new CompositionEvent("compositionend", { bubbles: true }),
    ),
  );
  await message.press("Enter");
  await expect(page.getByText("hello from keyboard")).toBeVisible();
  await expect(page.getByTestId("tool-activity")).toContainText(
    "search · Completed",
  );
  await expect(page.getByText("Run the approved command?")).toBeVisible();
  await page.getByRole("button", { name: "Approve request" }).click();
  await expect(page.getByLabel("Approval status acknowledged")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Stop response" }),
  ).toBeVisible();
  await expect(message).toBeEnabled();
  await message.fill("draft while response runs");
  await expect(message).toHaveValue("draft while response runs");
  await page.getByRole("button", { name: "Stop response" }).click();
  await expect(page.getByRole("button", { name: "Stop response" })).toHaveCount(
    0,
  );

  await stopEntered.promise;
  const send = state.calls.find((call) => call.op === "ai.send");
  expect(send?.body.text).toBe("hello from keyboard");
  const decision = state.calls.find((call) => call.op === "ai.decide");
  expect(decision?.body.decision_token).toBe("decision-token");
  expect(decision?.body.decision).toBe("approve");
  expect(state.calls.some((call) => call.op === "ai.stop")).toBe(true);
});

test("shows every approval state only after the backend confirms a decision", async ({
  page,
}) => {
  const confirmation = deferred();
  const decideEntered = deferred();
  const state: FixtureState = {
    events: [],
    snapshot: {
      ...storedSnapshot(),
      pending_approvals: [
        {
          id: 21,
          run_id: 8,
          kind: "command",
          summary: "Approve the first command",
          state: "pending",
        },
        {
          id: 22,
          run_id: 8,
          kind: "file_change",
          summary: "Approve the file change",
          state: "pending",
        },
        {
          id: 23,
          run_id: 8,
          kind: "command",
          summary: "Expired command",
          state: "expired",
        },
        {
          id: 24,
          run_id: 8,
          kind: "command",
          summary: "Unknown command",
          state: "unknown",
        },
      ],
    },
    streams: [[]],
    streamCursors: [],
    calls: [],
    entered: { "ai.decide": decideEntered.release },
    decisionGate: confirmation.promise,
  };
  await installRoutes(page, state);
  await page.addInitScript(
    (snapshot) =>
      sessionStorage.setItem(
        "sc-runtime-ui:ai-session:/api",
        JSON.stringify(snapshot),
      ),
    state.snapshot,
  );
  await page.goto(`${baseUrl}/test/ai/fixture.html`);
  await page.getByRole("button", { name: "Open AI panel" }).click();

  await expect(page.getByLabel("Approval status pending")).toHaveCount(2);
  await expect(page.getByLabel("Approval status Expired")).toBeVisible();
  await expect(page.getByLabel("Approval status Unknown")).toBeVisible();
  await expect(page.getByTestId("panel-announcements")).toContainText(
    "2 approvals available",
  );
  await page.getByRole("button", { name: "Approve request" }).first().click();
  await decideEntered.promise;
  await expect(
    page.getByRole("button", { name: "Approve request" }).first(),
  ).toBeDisabled();
  await expect(page.getByLabel("Approval status acknowledged")).toHaveCount(0);
  expect(state.calls.some((call) => call.op === "ai.decide")).toBe(true);
  confirmation.release();
  await expect(page.getByLabel("Approval status acknowledged")).toBeVisible();
  await expect(page.getByTestId("panel-announcements")).toContainText(
    "1 approval available",
  );

  await page.getByRole("button", { name: "Decline request" }).click();
  await expect(page.getByLabel("Approval status declined")).toBeVisible();
  await expect(page.getByTestId("panel-announcements")).toContainText(
    "0 approvals available",
  );
});

test("renders the returned sc-error hint", async ({ page }) => {
  const state: FixtureState = {
    events: [],
    snapshot: storedSnapshot(),
    streams: [[], []],
    streamCursors: [],
    calls: [],
    sendFailure: true,
  };
  await installRoutes(page, state);
  await page.addInitScript(() => sessionStorage.clear());
  await page.goto(`${baseUrl}/test/ai/fixture.html`);
  await page.getByRole("button", { name: "Open AI panel" }).click();
  await page.getByRole("combobox", { name: "Profile" }).click();
  await page.getByRole("option", { name: /fixture/ }).click();
  await page.getByRole("button", { name: "Start conversation" }).click();
  await page.getByRole("textbox", { name: "Message" }).fill("hello");
  await page.getByRole("button", { name: "Send message" }).click();
  await expect(page.getByRole("alert")).toContainText(
    "The AI service could not be reached.",
  );
  await expect(page.getByTestId("error-hint")).toHaveText(
    "Check the daemon connection and try again.",
  );
});

test("keeps the transcript usable at narrow width and exposes Jump to latest", async ({
  page,
}) => {
  const events = Array.from({ length: 35 }, (_, index) =>
    storedEvent(index + 1, "user_message", { text: `message ${index + 1}` }),
  );
  const state: FixtureState = {
    events,
    snapshot: storedSnapshot(),
    streams: [[], [storedEvent(36, "text_delta", { text: "new tail" })]],
    streamCursors: [],
    calls: [],
  };
  await installRoutes(page, state);
  await page.addInitScript(
    (snapshot) =>
      sessionStorage.setItem(
        "sc-runtime-ui:ai-session:/api",
        JSON.stringify(snapshot),
      ),
    state.snapshot,
  );
  await page.setViewportSize({ width: 360, height: 640 });
  await page.goto(`${baseUrl}/test/ai/fixture.html`);
  await page.getByRole("button", { name: "Open AI panel" }).click();
  const log = page.getByRole("log");
  await expect(log).toContainText("message 35");
  await log.evaluate((element) => {
    element.scrollTop = 0;
  });
  await page.getByRole("button", { name: "Reconnect AI stream" }).click();
  await expect(log).toContainText("new tail");
  await page.getByRole("button", { name: "Jump to latest" }).click();
  await expect(
    page.getByRole("button", { name: "Jump to latest" }),
  ).toHaveCount(0);
  const widths = await page.locator("body").evaluate((element) => ({
    scroll: element.scrollWidth,
    client: element.clientWidth,
  }));
  expect(widths.scroll).toBeLessThanOrEqual(widths.client);
  await expect(
    page.getByRole("button", { name: "Send message" }),
  ).toBeVisible();
});

test("keeps panel controls reachable at a narrow desktop viewport", async ({
  page,
}) => {
  const state: FixtureState = {
    events: [],
    snapshot: {
      ...storedSnapshot(),
      pending_approvals: [
        {
          id: 31,
          run_id: 8,
          kind: "command",
          summary: "Desktop approval",
          state: "pending",
        },
      ],
    },
    streams: [[]],
    streamCursors: [],
    calls: [],
  };
  await installRoutes(page, state);
  await page.addInitScript(
    (snapshot) =>
      sessionStorage.setItem(
        "sc-runtime-ui:ai-session:/api",
        JSON.stringify(snapshot),
      ),
    state.snapshot,
  );
  await page.setViewportSize({ width: 1024, height: 768 });
  await page.goto(`${baseUrl}/test/ai/fixture.html`);
  await page.getByRole("button", { name: "Open AI panel" }).click();

  await expect(
    page.getByRole("button", { name: "New conversation" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Reconnect AI stream" }),
  ).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Message" })).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Send message" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Approve request" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Decline request" }),
  ).toBeVisible();
});

test("live terminal events settle only their pending approvals and persist every card", async ({
  page,
}) => {
  const event = (
    seq: number,
    runId: number,
    kind: string,
    data?: Record<string, unknown>,
  ): WireEvent => ({
    ...storedEvent(seq, kind, data),
    run_id: runId,
  });
  const request = (seq: number, runId: number, id: number, summary: string) =>
    event(seq, runId, "approval_requested", {
      approval_id: id,
      kind: "command",
      summary,
    });
  const state: FixtureState = {
    events: [],
    snapshot: storedSnapshot(),
    streamCursors: [],
    calls: [],
    streams: [
      [
        event(1, 8, "run_started"),
        request(2, 8, 21, "Expire me"),
        request(3, 8, 22, "Already resolved"),
        event(4, 8, "approval_resolved", {
          approval_id: 22,
          decision: "approve",
        }),
        event(5, 9, "run_started"),
        request(6, 9, 23, "Become unknown"),
        event(7, 10, "run_started"),
        request(8, 10, 24, "Stay pending"),
      ],
      [
        event(9, 8, "run_finished", { state: "failed" }),
        event(10, 9, "outcome_unknown"),
        event(11, 10, "run_finished", { state: "completed" }),
      ],
      [],
    ],
  };
  await installRoutes(page, state);
  await page.goto(`${baseUrl}/test/ai/fixture.html`);
  await page.evaluate(
    (snapshot) =>
      sessionStorage.setItem(
        "sc-runtime-ui:ai-session:/api",
        JSON.stringify(snapshot),
      ),
    state.snapshot,
  );
  await page.getByRole("button", { name: "Open AI panel" }).click();
  const card = (summary: string) =>
    page.getByTestId("approval-card").filter({ hasText: summary });
  await expect(
    card("Expire me").getByLabel("Approval status pending"),
  ).toBeVisible();
  await expect(
    card("Become unknown").getByLabel("Approval status pending"),
  ).toBeVisible();
  await expect(
    card("Already resolved").getByLabel("Approval status acknowledged"),
  ).toBeVisible();
  await expect(
    card("Stay pending").getByLabel("Approval status pending"),
  ).toBeVisible();
  await expect(page.getByTestId("stream-state")).toHaveText("Reconnecting");
  await page.getByRole("button", { name: "Reconnect AI stream" }).click();
  await expect(
    card("Expire me").getByLabel("Approval status Expired"),
  ).toBeVisible();
  await expect(
    card("Become unknown").getByLabel("Approval status Unknown"),
  ).toBeVisible();
  await expect(
    card("Already resolved").getByLabel("Approval status acknowledged"),
  ).toBeVisible();
  await expect(
    card("Stay pending").getByLabel("Approval status pending"),
  ).toBeVisible();
  await expect(
    card("Expire me").getByRole("button", { name: "Approve request" }),
  ).toHaveCount(0);
  await expect(
    card("Become unknown").getByRole("button", { name: "Decline request" }),
  ).toHaveCount(0);
  await page.reload();
  await page.getByRole("button", { name: "Open AI panel" }).click();
  await expect(
    card("Expire me").getByLabel("Approval status Expired"),
  ).toBeVisible();
  await expect(
    card("Become unknown").getByLabel("Approval status Unknown"),
  ).toBeVisible();
  await expect(
    card("Already resolved").getByLabel("Approval status acknowledged"),
  ).toBeVisible();
  await expect(
    card("Stay pending").getByLabel("Approval status pending"),
  ).toBeVisible();
});

test("labels native tool approvals as Tool", async ({ page }) => {
  const state: FixtureState = {
    events: [],
    snapshot: {
      ...storedSnapshot(),
      pending_approvals: [
        {
          id: 91,
          run_id: 8,
          kind: "tool",
          summary: "Inspect the workspace",
          state: "pending",
        },
      ],
    },
    streams: [[]],
    streamCursors: [],
    calls: [],
  };
  await installRoutes(page, state);
  await page.addInitScript(
    (snapshot) =>
      sessionStorage.setItem(
        "sc-runtime-ui:ai-session:/api",
        JSON.stringify(snapshot),
      ),
    state.snapshot,
  );
  await page.goto(`${baseUrl}/test/ai/fixture.html`);
  await page.getByRole("button", { name: "Open AI panel" }).click();
  await expect(page.getByTestId("approval-card")).toContainText(
    "Tool: Inspect the workspace",
  );
  await expect(page.getByTestId("approval-card")).not.toContainText("Command:");
});

test("labels streamed native tool approvals as Tool", async ({ page }) => {
  const state: FixtureState = {
    events: [],
    snapshot: storedSnapshot(),
    streams: [
      [
        storedEvent(1, "approval_requested", {
          approval_id: 91,
          kind: "tool",
          summary: "Inspect the workspace live",
        }),
      ],
    ],
    streamCursors: [],
    calls: [],
  };
  await installRoutes(page, state);
  await page.addInitScript(
    (snapshot) =>
      sessionStorage.setItem(
        "sc-runtime-ui:ai-session:/api",
        JSON.stringify(snapshot),
      ),
    state.snapshot,
  );
  await page.goto(`${baseUrl}/test/ai/fixture.html`);
  await page.getByRole("button", { name: "Open AI panel" }).click();
  await expect(page.getByTestId("approval-card")).toContainText(
    "Tool: Inspect the workspace live",
  );
  await expect(page.getByTestId("approval-card")).not.toContainText("Command:");
});
