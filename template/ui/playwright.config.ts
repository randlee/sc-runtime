import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './test',
  testMatch: 'smoke.spec.ts',
  use: { browserName: 'chromium' },
});
