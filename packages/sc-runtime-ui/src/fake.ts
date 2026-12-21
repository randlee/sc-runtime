import {
  failure,
  isEnvelope,
  VERSION,
  type AppClient,
  type Envelope,
} from "./client.js";

export function fakeClient(
  handlers: Record<string, (input: unknown) => unknown | Promise<unknown>>,
): AppClient {
  return {
    async call<I, O>(op: string, input: I): Promise<Envelope<O>> {
      const handler = handlers[op];
      if (!handler)
        return failure(
          "not_found",
          "CLIENT.UNKNOWN_OP",
          `no handler for ${op}`,
        );
      const result = await handler(input);
      return isEnvelope(result)
        ? (result as Envelope<O>)
        : { version: VERSION, ok: true, data: result as O, error: null };
    },
  };
}
