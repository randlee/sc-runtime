import { spawn, type ChildProcess } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { fileURLToPath } from 'node:url';

let daemon: ChildProcess;
let baseUrl: string;

test.beforeAll(async () => {
  const uiDir = fileURLToPath(new URL('..', import.meta.url));
  const projectDir = join(uiDir, '..');
  const manifest = await readFile(join(projectDir, 'crates/daemon/Cargo.toml'), 'utf8');
  const packageName = manifest.match(/^name\s*=\s*"([^"]+)"/m)?.[1];
  if (!packageName) throw new Error('daemon package name missing');
  daemon = spawn('cargo', ['run', '-p', packageName, '--', '--endpoint', 'tcp:127.0.0.1:0'], {
    cwd: projectDir,
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  baseUrl = await new Promise<string>((resolve, reject) => {
    let output = '';
    daemon.stdout?.setEncoding('utf8');
    daemon.stdout?.on('data', (chunk: string) => {
      output += chunk;
      const match = output.match(/listening on (http:\/\/[^\s]+)/);
      if (match) resolve(match[1]);
    });
    daemon.stderr?.on('data', (chunk: Buffer) => process.stderr.write(chunk));
    daemon.once('error', reject);
    daemon.once('exit', code => reject(new Error(`daemon exited before binding (${code}): ${output}`)));
  });
});

test.afterAll(async () => {
  if (!daemon || daemon.exitCode !== null) return;
  daemon.kill('SIGTERM');
  await new Promise<void>(resolve => daemon.once('exit', () => resolve()));
});

test('web UI is served with API routes taking priority', async ({ page, request }) => {
  await page.goto(`${baseUrl}/`);
  await page.getByLabel('Name').fill('smoke');
  await page.getByTestId('submit').click();
  await expect(page.getByTestId('widget')).toContainText('smoke');
  await page.goto(`${baseUrl}/no-such-screen`);
  await expect(page.getByRole('heading', { name: 'Widgets' })).toBeVisible();
  const health = await request.get(`${baseUrl}/health`);
  expect(await health.text()).toContain('ok');
});
