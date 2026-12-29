import { describe, expect, it } from "vitest";
import { fakeClient } from "../src/fake.js";
import { httpClient } from "../src/http.js";
import { mcpClient } from "../src/mcp.js";
import { tauriClient } from "../src/tauri.js";

const success = {
  version: "1",
  ok: true,
  data: { x: 1 },
  error: null,
} as const;
const unreachable = {
  version: "1",
  ok: false,
  data: null,
  error: {
    schema: "sc-error/1",
    class: "UNAVAILABLE",
    severity: "error",
    code: "CLIENT.UNREACHABLE",
    message: "offline",
    details: {},
    hints: [],
    cause: [],
  },
} as const;
const toolError = {
  version: "1",
  ok: false,
  data: null,
  error: {
    schema: "sc-error/1",
    class: "INTERNAL",
    severity: "error",
    code: "CLIENT.TOOL_ERROR",
    message: "Tool returned no envelope",
    details: {},
    hints: [],
    cause: [],
  },
} as const;

describe("httpClient", () => {
  it("posts JSON to the operation path", async () => {
    let request: { url: string; init?: RequestInit } | undefined;
    const client = httpClient("/api/", async (input, init) => {
      request = { url: String(input), init };
      return Response.json(success);
    });
    expect(await client.call("items.get", { id: 2 })).toEqual(success);
    expect(request?.url).toBe("/api/ops/items.get");
    expect(request?.init?.method).toBe("POST");
    expect(request?.init?.headers).toEqual({
      "content-type": "application/json",
    });
    expect(request?.init?.body).toBe('{"id":2}');
  });
  it("returns the parsed envelope for a 4xx response", async () => {
    const failure = {
      version: "1",
      ok: false,
      data: null,
      error: {
        schema: "sc-error/1",
        class: "INVALID_INPUT",
        severity: "error",
        code: "INPUT.INVALID",
        message: "bad",
        details: { field: "name" },
        hints: ["Correct the name"],
        cause: [{ message: "invalid value" }],
      },
    };
    const client = httpClient(
      "",
      async () => new Response(JSON.stringify(failure), { status: 400 }),
    );
    expect(await client.call("items.get", {})).toEqual(failure);
  });
  it("encodes reserved operation characters into one segment", async () => {
    let url = "";
    const client = httpClient("", async (input) => {
      url = String(input);
      return Response.json(success);
    });
    await client.call("a/b?%", {});
    expect(url).toBe("/ops/a%2Fb%3F%25");
  });
  it("returns unreachable when fetch rejects", async () => {
    const client = httpClient("", async () => {
      throw new Error("offline");
    });
    expect(await client.call("x", {})).toEqual(unreachable);
  });
  it("returns unreachable for a malformed failure document", async () => {
    const client = httpClient("", async () =>
      Response.json({
        version: "1",
        ok: false,
        data: null,
        error: { schema: "sc-error/2", message: "broken" },
      }),
    );
    expect((await client.call("x", {})).error).toMatchObject({
      schema: "sc-error/1",
      code: "CLIENT.UNREACHABLE",
      class: "UNAVAILABLE",
      message: "Response was not an envelope",
    });
  });
  it("returns unreachable for a non-envelope body", async () => {
    const client = httpClient("", async () => Response.json({ nope: true }));
    expect((await client.call("x", {})).error).toMatchObject({
      code: "CLIENT.UNREACHABLE",
      message: "Response was not an envelope",
    });
  });
});
