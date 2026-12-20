import assert from 'node:assert/strict';
import { access, readdir, readFile } from 'node:fs/promises';
import { constants } from 'node:fs';
import { isAbsolute, join, resolve } from 'node:path';
import process from 'node:process';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const uiDir = fileURLToPath(new URL('..', import.meta.url));
const driverUrl = new URL('http://127.0.0.1:4444/');
const elementKey = 'element-6066-11e4-a52e-4f735466cecf';

async function driverRequest(method: string, route: string, body?: unknown) {
  const response = await fetch(new URL(route.replace(/^\/+/, ''), driverUrl), {
    method,
    headers: body === undefined ? undefined : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const payload = response.status === 204 ? {} : await response.json();
  const value = payload.value;
  if (!response.ok || value?.error) {
    throw new Error(
      `WebDriver ${method} ${route} failed (${response.status}): ${JSON.stringify(payload)}`,
    );
  }
  return value;
}

async function assertSharedScreensUseOnlyThePort() {
  const sourceDir = join(uiDir, 'src');
  const names = await readdir(sourceDir);
  const screens = names.filter(
    name => name.endsWith('.vue') || /^(App|WidgetForm)(?:\.|$)/.test(name),
  );
  assert.ok(screens.length > 0, 'no shared screen files were found');

  for (const name of screens) {
    const path = join(sourceDir, name);
    const source = await readFile(path, 'utf8');
    assert.doesNotMatch(source, /\bisTauri\b/, `${name} must not detect its shell`);

    const imports = [
      ...source.matchAll(/import\s+([^;]*?)\s+from\s*(['"])sc-runtime-ui\2\s*;?/g),
    ];
    const references = [...source.matchAll(/\bfrom\s*['"]sc-runtime-ui['"]/g)];
    assert.equal(imports.length, references.length, `${name} has an unsupported package import`);
    assert.ok(imports.length > 0, `${name} must import its port types`);

    for (const [, clause] of imports) {
      const named = clause.match(/^\s*(?:type\s+)?\{([\s\S]*)\}\s*$/);
      assert.ok(named, `${name} must use named AppClient/Host imports`);
      const bindings = named[1]
        .split(',')
        .map(binding => binding.trim().replace(/^type\s+/, '').split(/\s+as\s+/)[0])
        .filter(Boolean);
      assert.ok(bindings.length > 0, `${name} has an empty port import`);
      assert.ok(
        bindings.every(binding => binding === 'AppClient' || binding === 'Host'),
        `${name} may import only AppClient and Host`,
      );
    }
  }
}

async function findElement(sessionId: string, selector: string) {
  const result = await driverRequest('POST', `/session/${sessionId}/element`, {
    using: 'css selector',
    value: selector,
  });
  const id = result[elementKey];
  assert.equal(typeof id, 'string', `WebDriver did not return an element for ${selector}`);
  return id as string;
}

test('shared screens use only the AppClient and Host ports', async () => {
  await assertSharedScreensUseOnlyThePort();
});

test(
  'desktop opens the shared screen and creates a widget through the Tauri bridge',
  { timeout: 90_000 },
  async () => {
    const application = process.env.SC_DESKTOP_BINARY;
    assert.ok(application, 'SC_DESKTOP_BINARY must name the built desktop executable');
    assert.ok(isAbsolute(application), 'SC_DESKTOP_BINARY must be an absolute path');
    await access(resolve(application), constants.X_OK);

    const session = await driverRequest('POST', '/session', {
      capabilities: {
        alwaysMatch: {
          browserName: 'wry',
          'tauri:options': { application: resolve(application) },
        },
      },
    });
    const sessionId = session.sessionId;
    assert.equal(typeof sessionId, 'string', 'WebDriver did not return a session ID');

    try {
      await driverRequest('POST', `/session/${sessionId}/timeouts`, { implicit: 10_000 });
      const heading = await findElement(sessionId, 'h1');
      assert.equal(await driverRequest('GET', `/session/${sessionId}/element/${heading}/text`), 'Widgets');

      const name = await findElement(sessionId, 'input[name="name"]');
      const requestedName = 'desktop smoke';
      await driverRequest('POST', `/session/${sessionId}/element/${name}/value`, {
        text: requestedName,
        value: [...requestedName],
      });
      const submit = await findElement(sessionId, '[data-testid="submit"]');
      await driverRequest('POST', `/session/${sessionId}/element/${submit}/click`, {});

      const widget = await findElement(sessionId, '[data-testid="widget"]');
      const text = await driverRequest('GET', `/session/${sessionId}/element/${widget}/text`);
      assert.match(text, /desktop smoke/);
    } finally {
      await driverRequest('DELETE', `/session/${sessionId}`);
    }
  },
);
