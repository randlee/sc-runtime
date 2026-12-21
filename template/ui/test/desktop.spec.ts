import assert from 'node:assert/strict';
import { access } from 'node:fs/promises';
import { constants } from 'node:fs';
import { isAbsolute, resolve } from 'node:path';
import process from 'node:process';
import { test } from 'node:test';

const driverPort = process.env.SC_WEBDRIVER_PORT;
assert.ok(driverPort, 'SC_WEBDRIVER_PORT must name the harness driver port');
const driverUrl = new URL(`http://127.0.0.1:${driverPort}/`);
const elementKey = 'element-6066-11e4-a52e-4f735466cecf';
// Failure-only bound for one WebDriver request or in-page wait. Correct runs
// finish on events; this only turns a hang into a named failure.
const requestBound = 120_000;

async function driverRequest(method: string, route: string, body?: unknown) {
  const response = await fetch(new URL(route.replace(/^\/+/, ''), driverUrl), {
    method,
    signal: AbortSignal.timeout(requestBound),
    headers: body === undefined ? undefined : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  }).catch((error: unknown) => {
    throw new Error(`DESKTOP.SMOKE_HUNG: WebDriver ${method} ${route} got no response`, { cause: error });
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

async function findElement(sessionId: string, selector: string) {
  const result = await driverRequest('POST', `/session/${sessionId}/element`, {
    using: 'css selector',
    value: selector,
  });
  const id = result[elementKey];
  assert.equal(typeof id, 'string', `WebDriver did not return an element for ${selector}`);
  return id as string;
}

async function waitFor(sessionId: string, selector: string, text = '') {
  await driverRequest('POST', `/session/${sessionId}/execute/async`, {
    script: `const [selector, text, done] = arguments;
      const ready = () => { const node = document.querySelector(selector); return node && node.textContent.includes(text); };
      if (ready()) return done(true);
      const observer = new MutationObserver(() => { if (ready()) { observer.disconnect(); done(true); } });
      observer.observe(document.documentElement, { childList: true, subtree: true, characterData: true, attributes: true });`,
    args: [selector, text],
  });
}

test(
  'desktop opens the shared screen and creates a widget through the Tauri bridge',
  // Every wait below is event-driven (session creation returns once the window
  // exists; waitFor resolves on a DOM mutation). This bound is a hang backstop
  // only and never decides a correct run.
  { timeout: 300_000 },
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
      // WebDriver's default 30 s script timeout would race the event-driven
      // waitFor below; raise it to the failure-only bound.
      await driverRequest('POST', `/session/${sessionId}/timeouts`, { script: requestBound });
      await waitFor(sessionId, '[data-ready="true"]');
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

      await waitFor(sessionId, '[data-testid="widget"]', requestedName);
      const widget = await findElement(sessionId, '[data-testid="widget"]');
      const text = await driverRequest('GET', `/session/${sessionId}/element/${widget}/text`);
      assert.match(text, /desktop smoke/);
    } finally {
      await driverRequest('DELETE', `/session/${sessionId}`);
    }
  },
);
