import { describe, expect, it } from "vitest";
import { failure } from "../src/client.js";
import { fakeClient } from "../src/fake.js";

describe("fakeClient", () => {
  it("passes through a handler's failure envelope", async () => {
    const denied = failure("INVALID_INPUT", "INPUT.INVALID", "missing name");
    const client = fakeClient({ "items.create": async () => denied });
    expect(await client.call("items.create", {})).toEqual(denied);
  });

  it("wraps a plain handler result as a success", async () => {
    const client = fakeClient({ "items.get": () => ({ id: 2 }) });
    expect(await client.call("items.get", {})).toEqual({
      version: "1",
      ok: true,
      data: { id: 2 },
      error: null,
    });
  });

  it("returns not found for an unknown operation", async () => {
    const client = fakeClient({});
    expect((await client.call("missing.op", {})).error).toEqual({
      schema: "sc-error/1",
      class: "NOT_FOUND",
      severity: "error",
      code: "CLIENT.UNKNOWN_OP",
      message: "no handler for missing.op",
      details: {},
      hints: [],
      cause: [],
    });
  });
});
