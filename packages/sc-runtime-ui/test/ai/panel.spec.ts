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
  eventsAfterGate?: Promise<void>;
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

test.beforeAll(async () => {
  server = await createServer({
    configFile: false,
    root: resolve("."),
    plugins: [vue(), ui()],
    server: { host: "127.0.0.1", port: 0, strictPort: false },
  });
  await server.listen();
  const localUrl = server.resolvedUrls?.local[0];
  if (localUrl === undefined)
    throw new Error("Vite did not expose a local fixture URL");
  baseUrl = localUrl;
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
      case "ai.events_after": {
        if (state.eventsAfterGate !== undefined) await state.eventsAfterGate;
        const cursor = Number(body.cursor ?? 0);
        const events = state.events.filter((event) => event.seq > cursor);
        await reply(route, {
          events,
          version: 1,
          next_cursor: events.at(-1)?.seq ?? cursor,
          has_more: false,
        });
        return;
      }
      case "ai.send": {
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
    const events = state.streams.shift() ?? [];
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
  const eventsAfter = deferred();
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
      [
        storedEvent(2, "text_delta", { text: "Earlier answer" }),
        storedEvent(3, "text_delta", { text: " plus live" }),
      ],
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
    eventsAfterGate: eventsAfter.promise,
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
  expect(state.calls.map((call) => call.op)).toContain("ai.profiles");
  eventsAfter.release();
  await expect(page.getByText("Earlier question")).toBeVisible();
  await expect(page.getByText("Earlier answer plus live")).toBeVisible();
  await expect(page.getByText("Restore the pending approval")).toBeVisible();
  await expect(page.getByTestId("stream-state")).toHaveText("Reconnecting");
  expect(state.streamCursors).toEqual([2]);

  const afterOpen = await computedPageStyles();
  expect(afterOpen).toEqual(before);

  await page.getByRole("button", { name: "Reconnect AI stream" }).click();
  await expect(page.getByTestId("tool-activity")).toContainText(
    "inspect · Running",
  );
  expect(state.streamCursors).toEqual([2, 3]);
  await expect(page.getByText("Earlier answer plus live")).toHaveCount(1);
  await expect(page.getByText("Earlier answer plus live")).toBeVisible();
  await expect(page.getByRole("log")).toContainText("Earlier answer plus live");
});

test("creates and controls a session with keyboard-safe IME entry and approval actions", async ({
  page,
}) => {
  const state: FixtureState = {
    events: [],
    snapshot: storedSnapshot(),
    streams: [[], [], []],
    streamCursors: [],
    calls: [],
  };
  await installRoutes(page, state);
  await page.addInitScript(() => sessionStorage.clear());
  await page.goto(`${baseUrl}/test/ai/fixture.html`);
  await page.getByRole("button", { name: "Open AI panel" }).click();
  await page.getByRole("combobox", { name: "Profile" }).click();
  const profileMenu = page.getByRole("listbox");
  await expect(profileMenu).toBeVisible();
  await expect
    .poll(() =>
      profileMenu.evaluate(
        (element) => getComputedStyle(element).backgroundColor,
      ),
    )
    .not.toBe("rgba(0, 0, 0, 0)");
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
  await expect(page.getByLabel("Approval status approved")).toBeVisible();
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

  const send = state.calls.find((call) => call.op === "ai.send");
  expect(send?.body.text).toBe("hello from keyboard");
  const decision = state.calls.find((call) => call.op === "ai.decide");
  expect(decision?.body.decision_token).toBe("decision-token");
  expect(decision?.body.decision).toBe("approve");
  expect(state.calls.some((call) => call.op === "ai.stop")).toBe(true);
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
