import { failure, isEnvelope, type AppClient } from "./client.js";
export type Invoke = <T>(command: string, args: unknown) => Promise<T>;
export function tauriClient(invoke: Invoke): AppClient {
  return {
    async call(op, input) {
      try {
        const v: unknown = await invoke("plugin:sc|call", { op, input });
        return isEnvelope(v)
          ? (v as never)
          : failure(
              "unavailable",
              "CLIENT.UNREACHABLE",
              "Response was not an envelope",
            );
      } catch (e) {
        return failure(
          "unavailable",
          "CLIENT.UNREACHABLE",
          e instanceof Error ? e.message : String(e),
        );
      }
    },
  };
}
