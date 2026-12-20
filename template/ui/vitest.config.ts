import { defineConfig } from 'vitest/config';
export default defineConfig({ test: { environment: 'jsdom', include: ['test/WidgetForm.test.ts', 'test/check-types.test.ts'] } });
