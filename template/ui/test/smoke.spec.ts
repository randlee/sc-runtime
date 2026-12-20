import { expect, test } from '@playwright/test';
test('web UI is served with API routes taking priority', async ({ page, request }) => {
  await page.goto('/');
  await page.getByLabel('Name').fill('smoke');
  await page.getByTestId('submit').click();
  await expect(page.getByTestId('widget')).toContainText('smoke');
  await page.goto('/no-such-screen');
  await expect(page.getByRole('heading', { name: 'Widgets' })).toBeVisible();
  const health = await request.get('/health');
  expect(await health.text()).toContain('ok');
});
