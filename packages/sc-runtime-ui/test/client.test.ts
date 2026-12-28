import { describe, expect, it } from "vitest";
import { isScError } from "@synaptic-canvas/sc-error";
import { failure, isEnvelope, VERSION } from "../src/client.js";

describe("isEnvelope", () => {
  it("rejects an incomplete failure envelope", () => {
    expect(isEnvelope({ ok: false })).toBe(false);
  });

  it("checks the success and failure shapes", () => {
    const invalid = failure("INVALID_INPUT", "INPUT.INVALID", "bad");
    const valid = { version: VERSION, ok: true, data: 42, error: null };
    expect(isEnvelope(valid)).toBe(true);
    expect(isEnvelope(invalid)).toBe(true);
    expect(isScError(invalid.error)).toBe(true);
    expect(isEnvelope({ ...valid, version: 1 })).toBe(false);
    expect(isEnvelope({ ...valid, error: invalid.error })).toBe(false);
    expect(isEnvelope({ version: VERSION, ok: true, error: null })).toBe(false);
    expect(isEnvelope({ ...invalid, data: 42 })).toBe(false);
    expect(isEnvelope({ ...invalid, error: null })).toBe(false);
    expect(isEnvelope({ ...invalid, error: "not an object" })).toBe(false);
    expect(isEnvelope({ ...invalid, error: [] })).toBe(false);
    const { code: _code, ...withoutCode } = invalid.error;
    expect(isEnvelope({ ...invalid, error: withoutCode })).toBe(false);
    expect(
      isEnvelope({
        ...invalid,
        error: { ...invalid.error, schema: "sc-error/2" },
      }),
    ).toBe(false);
  });
});
