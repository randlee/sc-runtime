import type { components } from "./generated/envelope.js";
export type OpError = components["schemas"]["OpError"];
export type Envelope<T> =
  | { version: string; ok: true; data: T; error: null }
  | { version: string; ok: false; data: null; error: OpError };
export interface AppClient {
  call<I, O>(op: string, input: I): Promise<Envelope<O>>;
}
export function failure(
  kind: OpError["kind"],
  code: string,
  message: string,
): Envelope<never> {
  return {
    version: "1",
    ok: false,
    data: null,
    error: { kind, code, message, details: null, suggested_action: null },
  };
}
export function isEnvelope(v: unknown): v is Envelope<unknown> {
  return (
    typeof v === "object" &&
    v !== null &&
    "ok" in v &&
    typeof (v as { ok?: unknown }).ok === "boolean"
  );
}
