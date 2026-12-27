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

describe("mcpClient", () => {
  it("maps dots in operation names and returns structured content", async () => {
    let name = "";
    const client = mcpClient(async (tool) => {
      name = tool;
      return { structuredContent: success };
    });
    expect(await client.call("items.get", {})).toEqual(success);
    expect(name).toBe("items_get");
  });
  it("returns tool error when structured content is missing", async () => {
    const client = mcpClient(async () => ({}));
    expect(await client.call("x", {})).toEqual(toolError);
  });
  it("maps JSON-RPC invalid params to invalid input", async () => {
    const client = mcpClient(async () => {
      throw { code: -32602, message: "invalid params" };
    });
    expect((await client.call("x", {})).error).toEqual({
      schema: "sc-error/1",
      class: "INVALID_INPUT",
      severity: "error",
      code: "INPUT.INVALID",
      message: "invalid params",
      details: {},
      hints: [],
      cause: [],
    });
  });
  it("reads invalid params without stringifying the error object", async () => {
    const client = mcpClient(async () => {
      throw Object.assign(Object.create(null), {
        code: -32602,
        message: "invalid params",
      });
    });
    expect((await client.call("x", {})).error).toMatchObject({
      schema: "sc-error/1",
      class: "INVALID_INPUT",
      severity: "error",
      code: "INPUT.INVALID",
      message: "invalid params",
    });
  });
});
