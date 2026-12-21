import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './test',
  testMatch: ['smoke.spec.ts'{% if mcp_app %}, 'view.spec.ts'{% endif %}],
  use: { browserName: 'chromium' },
});
