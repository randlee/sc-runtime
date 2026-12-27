import { isScError, type ScError } from "@synaptic-canvas/sc-error";
import type {
  EnvelopeFailure as GeneratedFailure,
  EnvelopeSuccess,
} from "./generated/envelope.js";

export type { ScError };
export type EnvelopeFailure = Omit<GeneratedFailure, "error"> & {
  error: ScError;
};
export type Envelope<T> =
  | (Omit<EnvelopeSuccess, "data"> & { data: T })
  | EnvelopeFailure;
export interface AppClient {
  call<I, O>(op: string, input: I): Promise<Envelope<O>>;
}

export const VERSION = "1";

export function failure(
  errorClass: ScError["class"],
  code: string,
  message: string,
): EnvelopeFailure {
  return {
    version: VERSION,
    ok: false,
    data: null,
    error: {
      schema: "sc-error/1",
      class: errorClass,
      severity: "error",
      code,
      message,
      details: {},
      hints: [],
      cause: [],
    },
  };
}

export function isEnvelope(value: unknown): value is Envelope<unknown> {
  if (typeof value !== "object" || value === null) return false;
  const { version, ok, data, error } = value as Partial<Envelope<unknown>>;
  return (
    typeof version === "string" &&
    Object.hasOwn(value, "data") &&
    (ok === true
      ? error === null
      : ok === false && data === null && isScError(error))
  );
}

export const errorMessage = (cause: unknown): string =>
  cause instanceof Error ? cause.message : String(cause);

export async function settle<T>(
  receive: () => Promise<unknown>,
  onFailure = (cause: unknown) =>
    failure("UNAVAILABLE", "CLIENT.UNREACHABLE", errorMessage(cause)),
  invalid = "Response was not an envelope",
): Promise<Envelope<T>> {
  try {
    const value = await receive();
    return isEnvelope(value) ? (value as Envelope<T>) : onFailure(invalid);
  } catch (cause) {
    return onFailure(cause);
  }
}
