import { spawn, type ChildProcess } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { expect, test } from '@playwright/test';
import { fileURLToPath } from 'node:url';

let daemon: ChildProcess;
let baseUrl: string;
let instanceRoot: string;

test.beforeAll(async ({}, testInfo) => {
  testInfo.setTimeout(120_000);
  const uiDir = fileURLToPath(new URL('..', import.meta.url));
  const projectDir = join(uiDir, '..');
  const manifest = await readFile(join(projectDir, 'crates/daemon/Cargo.toml'), 'utf8');
  const packageName = manifest.match(/^name\s*=\s*"([^"]+)"/m)?.[1];
  if (!packageName) throw new Error('daemon package name missing');
  const appName = packageName.replace(/-daemon$/, '');
  const instanceKey = `${appName.replaceAll('-', '_').toUpperCase()}__INSTANCE_ROOT`;
  instanceRoot = await mkdtemp(join(tmpdir(), 'widget-ui-smoke-'));
  const targetDir = resolve(projectDir, process.env.CARGO_TARGET_DIR ?? 'target');
  const executable = join(targetDir, 'debug', `${packageName}${process.platform === 'win32' ? '.exe' : ''}`);
  daemon = spawn(executable, ['--endpoint', 'tcp:127.0.0.1:0'], {
    cwd: projectDir,
    stdio: ['ignore', 'pipe', 'pipe'],
    env: { ...process.env, [instanceKey]: instanceRoot },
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

test.afterAll(async ({}, testInfo) => {
  testInfo.setTimeout(30_000);
  if (daemon?.pid && daemon.exitCode === null && daemon.signalCode === null) {
    await new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => {
        daemon.kill('SIGKILL');
        reject(new Error('daemon did not exit after SIGTERM'));
      }, 10_000);
      daemon.once('exit', () => { clearTimeout(timer); resolve(); });
      daemon.kill('SIGTERM');
    });
  }
  if (instanceRoot) await rm(instanceRoot, { recursive: true, force: true });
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
