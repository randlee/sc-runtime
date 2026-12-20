import { settle, type AppClient } from "./client.js";
export type Invoke = <T>(command: string, args: unknown) => Promise<T>;
export function tauriClient(invoke: Invoke): AppClient {
  return {
    call: (op, input) => settle(() => invoke("plugin:sc|call", { op, input })),
  };
}
