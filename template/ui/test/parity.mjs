import { readFile } from 'node:fs/promises';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import { mcpClient } from 'sc-runtime-ui';

const [baseUrl, createdId = '00000000-0000-0000-0000-000000000000'] = process.argv.slice(2);
if (!baseUrl) throw new Error('PARITY.BASE_URL_REQUIRED');
const cases = JSON.parse(await readFile(new URL('../parity.json', import.meta.url), 'utf8'));
function inputFor(value) {
  return JSON.parse(JSON.stringify(value).replaceAll('$CREATED_ID', createdId));
}
const http = [];
for (const item of cases) {
  const response = await fetch(`${baseUrl}/ops/${encodeURIComponent(item.op)}`, {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(inputFor(item.input)),
  });
  http.push(await response.json());
}
const output = { http };
if (process.env.SC_PARITY_MCP === '1') {
  const client = new Client({ name: 'sc-runtime-ui-parity', version: '0.1.0' });
  const transport = new StreamableHTTPClientTransport(new URL('/mcp', baseUrl));
  await client.connect(transport);
  try {
    const callServerTool = async (name, args) => {
      const result = await client.callTool({ name, arguments: args });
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
