import { startDaemon, stopDaemon } from './daemon';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { createServer, type ViteDevServer } from 'vite';

const isolated = process.env.SC_RUNTIME_EPHEMERAL_CI === '1'
  && process.env.GITHUB_ACTIONS === 'true'
  && process.env.RUNNER_ENVIRONMENT === 'github-hosted';
test.skip(!isolated, 'Real daemon smoke runs only on a GitHub-hosted ephemeral runner');
let daemon: Awaited<ReturnType<typeof startDaemon>> | undefined;
let host: ViteDevServer | undefined;
let hostUrl: string;

test.beforeAll(async ({}, info) => {
  info.setTimeout(720_000);
  const uiDir = fileURLToPath(new URL('..', import.meta.url));
  const projectDir = join(uiDir, '..');
  const html = await readFile(join(uiDir, 'dist/view.html'), 'utf8');
  daemon = await startDaemon();
  const baseUrl = daemon.url;
  host = await createServer({
    configFile: false, root: uiDir,
    server: { host: '127.0.0.1', port: 0, proxy: { '/mcp': { target: baseUrl, changeOrigin: true } } },
    plugins: [{ name: 'built-view', configureServer(server) {
      server.middlewares.use((req, res, next) => {
        if (req.url !== '/view.html') return next();
        res.setHeader('content-type', 'text/html');
        res.end(html);
      });
    } }],
  });
  await host.listen();
  const address = host.httpServer?.address();
  if (!address || typeof address === 'string') throw new Error('View host did not bind TCP');
  hostUrl = `http://127.0.0.1:${address.port}`;
});

test.afterAll(async ({}, info) => {
  info.setTimeout(45_000);
  try {
    if (host) {
      let timer: ReturnType<typeof setTimeout> | undefined;
      try {
        await Promise.race([
          host.close(),
          new Promise<never>((_, reject) => { timer = setTimeout(() => reject(new Error('View host did not close')), 10_000); }),
        ]);
      } finally { if (timer) clearTimeout(timer); }
    }
  } finally {
    if (daemon) await stopDaemon(daemon);
  }
});

test('View creates a widget through the host and real MCP route', async ({ page }) => {
  await page.goto(`${hostUrl}/test/view-host.html`);
  const view = page.frameLocator('iframe');
  await view.locator('[name="name"]').fill('ui-test');
  await view.getByTestId('submit').click();
  await expect(view.getByTestId('widget')).toContainText('ui-test');
});
