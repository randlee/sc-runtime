import { failure, isEnvelope, type AppClient } from "./client.js";
export function httpClient(
  baseUrl = "",
  fetcher: typeof fetch = globalThis.fetch.bind(globalThis),
): AppClient {
  return {
    async call(op, input) {
      try {
        const r = await fetcher(
          `${baseUrl.replace(/\/$/, "")}/ops/${encodeURIComponent(op)}`,
          {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify(input),
          },
        );
        const v: unknown = await r.json();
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
