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

describe("tauriClient", () => {
  it("passes op and input to plugin:sc|call", async () => {
    let command = "";
    let args: unknown;
    const client = tauriClient(async (name, value) => {
      command = name;
      args = value;
      return success;
    });
    expect(await client.call("items.get", { id: 2 })).toEqual(success);
    expect(command).toBe("plugin:sc|call");
    expect(args).toEqual({ op: "items.get", input: { id: 2 } });
  });
  it("returns unreachable when invoke rejects", async () => {
    const client = tauriClient(async () => {
      throw new Error("offline");
    });
    expect(await client.call("x", {})).toEqual(unreachable);
  });
});
