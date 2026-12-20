import { failure, type AppClient, type Envelope } from "./client.js";
export function fakeClient(
  handlers: Record<string, (input: unknown) => unknown | Promise<unknown>>,
): AppClient {
  return {
    async call(op, input) {
      const h = handlers[op];
      return h
        ? ({
            version: "1",
            ok: true,
            data: await h(input),
            error: null,
          } as Envelope<never>)
        : failure("not_found", "CLIENT.UNKNOWN_OP", `no handler for ${op}`);
    },
  };
}
