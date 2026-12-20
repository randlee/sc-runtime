import { mkdir, cp, writeFile, chmod } from 'node:fs/promises';
import { spawnSync } from 'node:child_process';
import path from 'node:path';
const root = process.cwd();
function run(command, args) {
  const result = spawnSync(command, args, { stdio: 'inherit' });
  if (result.status !== 0) throw Error(`${command} exited ${result.status}`);
}
for (const variant of ['remote', 'stdio']) {
  const dir = path.join(root, 'bundles', variant);
  await mkdir(path.join(dir, 'server'), { recursive: true });
  const server = variant === 'remote' ? {
    type: 'node', entry_point: 'server/index.mjs',
    mcp_config: { command: 'node', args: ['${__dirname}/server/index.mjs', 'http://127.0.0.1:${user_config.port}/mcp', '--allow-http', '--transport', 'http-only'] }
  } : {
    type: 'binary', entry_point: 'server/widget-app-stdio',
    mcp_config: { command: '${__dirname}/server/widget-app-stdio', args: [] }
  };
  const manifest = {
    manifest_version: '0.3', name: `sc-runtime-j0b-${variant}`, version: '0.1.0',
    description: `Throwaway j-0b ${variant} MCP App spike`, author: { name: 'sc-runtime' },
    server, compatibility: { platforms: ['darwin'], ...(variant === 'remote' ? {runtimes: {node: '>=22'}} : {}) },
    ...(variant === 'remote' ? {user_config: {port: {type: 'number', title: 'Daemon port', description: 'Port of the separately running scratch HTTP daemon', default: 3000, min: 1, max: 65535, required: true}}} : {})
  };
  await writeFile(path.join(dir, 'manifest.json'), JSON.stringify(manifest, null, 2));
  if (variant === 'remote') {
    await writeFile(path.join(dir, 'server', 'index.mjs'), 'import "./node_modules/mcp-remote/dist/proxy.js";\n');
    await writeFile(path.join(dir, 'server', 'package.json'), JSON.stringify({private: true, type: 'module', dependencies: {'mcp-remote': '0.19.0'}}));
    await cp('remote-package-lock.json', path.join(dir, 'server', 'package-lock.json'));
    run('npm', ['ci', '--omit=dev', '--prefix', path.join(dir, 'server')]);
  } else {
    await cp('target/debug/widget-app-stdio', path.join(dir, 'server/widget-app-stdio'));
    run('strip', ['-x', path.join(dir, 'server/widget-app-stdio')]);
    await chmod(path.join(dir, 'server/widget-app-stdio'), 0o755);
  }
  run('node_modules/.bin/mcpb', ['validate', path.join(dir, 'manifest.json')]);
  await mkdir('artifacts', { recursive: true });
  run('node_modules/.bin/mcpb', ['pack', dir, path.join(root, 'artifacts', `j-0b-${variant}.mcpb`)]);
}
