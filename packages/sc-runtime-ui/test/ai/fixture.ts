import { createApp } from "vue";
import { httpClient } from "@synaptic-canvas/runtime-ui";

document
  .querySelector<HTMLButtonElement>("#open-panel")
  ?.addEventListener("click", async () => {
    const root = document.querySelector<HTMLElement>("#ai-root");
    if (root === null) return;
    root.dataset.loadState = "loading";
    try {
      const { AiPanel } = await import("@synaptic-canvas/runtime-ui/ai");
      const { createMemoryHistory, createRouter } = await import("vue-router");
      const router = createRouter({
        history: createMemoryHistory(),
        routes: [],
      });
      createApp(AiPanel, { client: httpClient("/api"), baseUrl: "/api" })
        .use(router)
        .mount("#ai-root");
      root.dataset.loadState = "ready";
    } catch (cause) {
      root.dataset.loadState = "error";
      root.textContent = String(cause);
      console.error(cause);
    }
  });
