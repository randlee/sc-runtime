import type {
  EnvelopeFailure,
  EnvelopeSuccess,
  OpError,
} from "./generated/envelope.js";

export type { OpError };
export type Envelope<T> =
  | (Omit<EnvelopeSuccess, "data"> & { data: T })
  | EnvelopeFailure;
export interface AppClient {
  call<I, O>(op: string, input: I): Promise<Envelope<O>>;
}

export const VERSION = "1";

export function failure(
  kind: OpError["kind"],
  code: string,
  message: string,
): EnvelopeFailure {
  return {
    version: VERSION,
    ok: false,
    data: null,
    error: { kind, code, message, details: null, suggested_action: null },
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
      : ok === false &&
        data === null &&
        typeof error === "object" &&
        error !== null &&
        !Array.isArray(error))
  );
}

export const errorMessage = (cause: unknown): string =>
  cause instanceof Error ? cause.message : String(cause);

export async function settle<T>(
  receive: () => Promise<unknown>,
  onFailure = (cause: unknown) =>
    failure("unavailable", "CLIENT.UNREACHABLE", errorMessage(cause)),
  invalid = "Response was not an envelope",
): Promise<Envelope<T>> {
  try {
    const value = await receive();
    return isEnvelope(value) ? (value as Envelope<T>) : onFailure(invalid);
  } catch (cause) {
    return onFailure(cause);
  }
}
