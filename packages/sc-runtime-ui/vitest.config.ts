import { configDefaults, defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    // Playwright runs this browser suite via npm run test:ai:browser.
    exclude: [...configDefaults.exclude, "test/ai/panel.spec.ts"],
  },
});
