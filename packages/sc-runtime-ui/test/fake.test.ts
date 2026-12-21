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
    kind: "unavailable",
    code: "CLIENT.UNREACHABLE",
    message: "offline",
    details: null,
    suggested_action: null,
  },
} as const;
const toolError = {
  version: "1",
  ok: false,
  data: null,
  error: {
    kind: "internal",
    code: "CLIENT.TOOL_ERROR",
    message: "Tool returned no envelope",
    details: null,
    suggested_action: null,
  },
} as const;

describe("fakeClient", () => {
  it("returns not found for an unknown operation", async () => {
    const client = fakeClient({});
    expect((await client.call("missing.op", {})).error).toEqual({
      kind: "not_found",
      code: "CLIENT.UNKNOWN_OP",
      message: "no handler for missing.op",
      details: null,
      suggested_action: null,
    });
  });
});
