import { spawn, type ChildProcess } from 'node:child_process';
import { once } from 'node:events';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { createServer, type ViteDevServer } from 'vite';

const isolated = process.env.SC_RUNTIME_EPHEMERAL_CI === '1'
  && process.env.GITHUB_ACTIONS === 'true'
  && process.env.RUNNER_ENVIRONMENT === 'github-hosted';
test.skip(!isolated, 'Real daemon smoke runs only on a GitHub-hosted ephemeral runner');
// Failure-only backstop; readiness and cleanup follow process events.
test.setTimeout(1_800_000);
test.use({ actionTimeout: 1_800_000, navigationTimeout: 1_800_000 });
let daemon: ChildProcess | undefined;
let host: ViteDevServer | undefined;
let hostUrl: string;

test.beforeAll(async () => {
  const uiDir = fileURLToPath(new URL('..', import.meta.url));
  const projectDir = join(uiDir, '..');
  const html = await readFile(join(uiDir, 'dist/view.html'), 'utf8');
  const manifest = await readFile(join(projectDir, 'crates/daemon/Cargo.toml'), 'utf8');
  const packageName = manifest.match(/^name\s*=\s*"([^"]+)"/m)?.[1];
  if (!packageName) throw new Error('daemon package name missing');
  const child = spawn('cargo', ['run', '-p', packageName, '--', '--endpoint', 'tcp:127.0.0.1:0'], {
    cwd: projectDir, stdio: ['ignore', 'pipe', 'pipe'],
  });
  daemon = child;
  const baseUrl = await new Promise<string>((resolve, reject) => {
    let output = '';
    child.stdout.setEncoding('utf8');
    child.stdout.on('data', (chunk: string) => {
      output += chunk;
      const match = output.match(/listening on (http:\/\/[^\s]+)/);
      if (match) resolve(match[1]);
    });
    child.stderr.on('data', (chunk: Buffer) => process.stderr.write(chunk));
    child.once('error', reject);
    child.once('exit', code => reject(new Error(`daemon exited before binding (${code}): ${output}`)));
  });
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

test.afterAll(async () => {
  await host?.close();
  if (!daemon || daemon.exitCode !== null || daemon.signalCode !== null) return;
  const exited = once(daemon, 'exit');
  daemon.kill('SIGTERM');
  await exited;
});

test('View creates a widget through the host and real MCP route', async ({ page }) => {
  await page.goto(`${hostUrl}/test/view-host.html`);
  const view = page.frameLocator('iframe');
  await view.locator('[name="name"]').fill('ui-test');
  await view.getByTestId('submit').click();
  await expect(view.getByTestId('widget')).toContainText('ui-test', { timeout: 1_800_000 });
});
