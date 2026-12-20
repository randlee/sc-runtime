// Live binaries and ext-apps SDK; the AppBridge here is a controlled test host,
// not Claude Desktop. Every wait follows a protocol response or readiness line.
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { createInterface } from 'node:readline';
import { once } from 'node:events';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { App } from '@modelcontextprotocol/ext-apps';
import { AppBridge } from '@modelcontextprotocol/ext-apps/app-bridge';
import { createWidget } from './ui/actions.js';
const root = process.cwd();
const uri = 'ui://widget/view.html';
const mime = 'text/html;profile=mcp-app';

async function startHttp(directory) {
  const child = spawn(path.join(root, 'target/debug/widget-app-daemon'), ['--endpoint', 'tcp:127.0.0.1:0'], {
    cwd: root, env: {...process.env, WIDGET_APP__INSTANCE_ROOT: directory}, stdio: ['ignore', 'pipe', 'inherit']
  });
  const lines = createInterface({input: child.stdout});
  const ready = new Promise((resolve, reject) => {
    lines.on('line', line => { if (line.startsWith('listening on http://')) resolve(line.slice('listening on '.length)); });
    child.once('error', reject);
    child.once('exit', code => reject(Error(`HTTP daemon exited ${code} before readiness`)));
  });
  try { return { child, url: await ready }; }
  catch (error) { child.kill(); throw error; }
}

for (const variant of ['stdio', 'remote']) {
  test(`${variant}: unpacked .mcpb serves View and real create/get via ext-apps App`, {timeout: 120000}, async () => {
    const directory = await mkdtemp(path.join(tmpdir(), 'j0b-'));
    let daemon;
    const client = new Client({name: 'j0b-probe', version: '0.1.0'}, {
      capabilities: {extensions: {'io.modelcontextprotocol/ui': {mimeTypes: [mime]}}}
    });
    const app = new App({name: 'j0b-view-probe', version: '0.1.0'}, {}, {autoResize: false});
    const bridge = new AppBridge(null, {name: 'controlled-host', version: '0.1.0'}, {serverTools: {}});
    try {
      const unpacked = path.join(directory, variant);
      const unpack = spawnSync(path.join(root, 'node_modules/.bin/mcpb'), ['unpack', path.join(root, `artifacts/j-0b-${variant}.mcpb`), unpacked], {stdio: 'inherit'});
      assert.equal(unpack.status, 0);
      const manifest = JSON.parse(await readFile(path.join(unpacked, 'manifest.json'), 'utf8'));
      let port;
      if (variant === 'remote') { daemon = await startHttp(path.join(directory, 'instance')); port = new URL(daemon.url).port; }
      const replace = value => value.replaceAll('${__dirname}', unpacked).replaceAll('${user_config.port}', port ?? '');
      await client.connect(new StdioClientTransport({
        command: replace(manifest.server.mcp_config.command), args: manifest.server.mcp_config.args.map(replace),
        env: {...process.env, J0B_DATABASE: path.join(directory, 'stdio.db')}, stderr: 'inherit'
      }));
      const capabilities = client.getServerCapabilities();
      assert.ok(capabilities.resources);
      assert.deepEqual(capabilities.extensions['io.modelcontextprotocol/ui'], {mimeTypes: [mime]});
      console.log(variant, 'get_info', JSON.stringify({protocolVersion: '2025-11-25', capabilities, serverInfo: client.getServerVersion()}));
      const tools = await client.listTools();
      const get = tools.tools.find(tool => tool.name === 'widget_get');
      assert.deepEqual(get._meta.ui, {resourceUri: uri, visibility: ['model', 'app']});
      const resources = await client.listResources();
      assert.equal(resources.resources[0].uri, uri);
      const view = await client.readResource({uri});
      assert.equal(view.contents[0].mimeType, mime);
      assert.equal(view.contents[0].text, await readFile('view-dist/index.html', 'utf8'));
      assert.doesNotMatch(view.contents[0].text, /<script[^>]+src=/i);
      assert.doesNotMatch(view.contents[0].text, /<link[^>]+href=/i);
      await assert.rejects(client.readResource({uri: 'ui://widget/missing.html'}));
      bridge.oncalltool = params => client.callTool(params);
      const [viewTransport, hostTransport] = InMemoryTransport.createLinkedPair();
      const delivered = Promise.withResolvers();
      app.ontoolresult = value => delivered.resolve(value);
      await bridge.connect(hostTransport);
      await app.connect(viewTransport);
      const result = await createWidget(app, `from-${variant}-view`);
      assert.equal(result.structuredContent.ok, true);
      assert.equal(result.structuredContent.data.name, `from-${variant}-view`);
      assert.ok(result.content.some(item => item.type === 'text' && item.text.length > 0));
      const readBack = await client.callTool({name: 'widget_get', arguments: {id: result.structuredContent.data.id}});
      assert.deepEqual(readBack.structuredContent, result.structuredContent);
      await bridge.sendToolInput({arguments: {id: result.structuredContent.data.id}});
      await bridge.sendToolResult(readBack);
      assert.deepEqual((await delivered.promise).structuredContent, result.structuredContent);
      const failure = await createWidget(app, ' ');
      assert.equal(failure.structuredContent.ok, false);
      assert.equal(failure.isError, true);
      console.log(variant, 'View bytes', Buffer.byteLength(view.contents[0].text), 'structuredContent round trip passed');
    } finally {
      await app.close(); await bridge.close(); await client.close();
      if (daemon && daemon.child.exitCode === null) { const exited = once(daemon.child, 'exit'); daemon.child.kill('SIGTERM'); await exited; }
      await rm(directory, {recursive: true, force: true});
    }
  });
}

test('direct resource reads work with an empty listing or omitted resource capability (protocol only)', {timeout: 120000}, async () => {
  const directory = await mkdtemp(path.join(tmpdir(), 'j0b-ablation-'));
  try {
    for (const flag of ['J0B_OMIT_LISTING', 'J0B_OMIT_CAPABILITY']) {
      const client = new Client({name: 'j0b-ablation', version: '0.1.0'}, {capabilities: {}});
      try {
        await client.connect(new StdioClientTransport({command: path.join(root, 'target/debug/widget-app-stdio'), env: {...process.env, [flag]: '1', J0B_DATABASE: path.join(directory, `${flag}.db`)}, stderr: 'inherit'}));
        assert.equal(Boolean(client.getServerCapabilities().resources), flag !== 'J0B_OMIT_CAPABILITY');
        const listed = await client.listResources();
        assert.equal(listed.resources.length, flag === 'J0B_OMIT_LISTING' ? 0 : 1);
        const view = await client.readResource({uri});
        assert.equal(view.contents[0].mimeType, mime);
        console.log(flag, 'listed', listed.resources.length, 'capability', Boolean(client.getServerCapabilities().resources), 'direct read passed');
      } finally { await client.close(); }
    }
  } finally { await rm(directory, {recursive: true, force: true}); }
});
