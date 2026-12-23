import { readFile } from 'node:fs/promises';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import { httpClient, mcpClient } from '@synaptic-canvas/runtime-ui';

const [baseUrl, createdId = '00000000-0000-0000-0000-000000000000'] = process.argv.slice(2);
if (!baseUrl) throw new Error('PARITY.BASE_URL_REQUIRED');
const cases = JSON.parse(await readFile(new URL('../parity.json', import.meta.url), 'utf8'));
function inputFor(value) {
  return JSON.parse(JSON.stringify(value).replaceAll('$CREATED_ID', createdId));
}
const http = [];
const httpAdapter = httpClient(baseUrl);
for (const item of cases) {
  http.push(await httpAdapter.call(item.op, inputFor(item.input)));
}
const output = { http };
if (process.env.SC_PARITY_MCP === '1') {
  const timeout = Number(process.env.SC_PARITY_HANG_GUARD_MS);
  if (!Number.isSafeInteger(timeout) || timeout <= 0) throw new Error('PARITY.HANG_GUARD_REQUIRED');
  const requestOptions = { timeout };
  const client = new Client({ name: 'sc-runtime-ui-parity', version: '0.1.0' });
  const transport = new StreamableHTTPClientTransport(new URL('/mcp', baseUrl));
  await client.connect(transport, requestOptions);
  try {
    const callServerTool = async (name, args) => {
      const result = await client.callTool({ name, arguments: args }, undefined, requestOptions);
      if (result.isError && !result.structuredContent) {
        const message = result.content.find(item => item.type === 'text')?.text ?? 'MCP tool rejected input';
        throw Object.assign(new Error(message), { code: -32602 });
      }
      return { structuredContent: result.structuredContent };
    };
    const adapter = mcpClient(callServerTool);
    output.mcp = [];
    for (const item of cases) {
      output.mcp.push(await adapter.call(item.op, inputFor(item.input)));
    }
  } finally {
    await client.close();
  }
}
process.stdout.write(`${JSON.stringify(output)}\n`);
