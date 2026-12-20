import { settle, type AppClient } from "./client.js";
export function httpClient(
  baseUrl = "",
  fetcher: typeof fetch = globalThis.fetch.bind(globalThis),
): AppClient {
  return {
    call(op, input) {
      const path = `${baseUrl.replace(/\/$/, "")}/ops/${encodeURIComponent(op)}`;
      return settle(() =>
        fetcher(path, {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify(input),
        }).then((response) => response.json()),
      );
    },
  };
}
