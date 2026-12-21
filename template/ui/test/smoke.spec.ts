import { expect, test } from '@playwright/test';
import { startDaemon, stopDaemon } from './daemon';

let daemon: Awaited<ReturnType<typeof startDaemon>>;
test.beforeAll(async ({}, info) => { info.setTimeout(720_000); daemon = await startDaemon(); });
test.afterAll(async () => { if (daemon) await stopDaemon(daemon); });

test('web UI is served with API routes taking priority', async ({ page, request }) => {
  await page.goto(`${daemon.url}/`);
  await page.getByLabel('Name').fill('smoke');
  await page.getByTestId('submit').click();
  await expect(page.getByTestId('widget')).toContainText('smoke');
  await page.goto(`${daemon.url}/no-such-screen`);
  await expect(page.getByRole('heading', { name: 'Widgets' })).toBeVisible();
  const health = await request.get(`${daemon.url}/health`);
  expect(await health.text()).toContain('ok');
});
