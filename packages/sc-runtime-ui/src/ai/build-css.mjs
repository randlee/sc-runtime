import { resolve } from "node:path";
import { build } from "vite";
import ui from "@nuxt/ui/vite";
import { scopePanelCss } from "./scope-css.mjs";

await build({
  configFile: false,
  plugins: [ui()],
  css: { postcss: { plugins: [scopePanelCss()] } },
  build: {
    outDir: resolve("dist/ai"),
    emptyOutDir: false,
    rollupOptions: {
      input: resolve("src/ai/panel.css"),
      output: { assetFileNames: "panel.css" },
    },
  },
});
