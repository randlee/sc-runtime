import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
const dir = await mkdtemp(join(tmpdir(), 'ui-types-'));
try {
  const out = join(dir, 'types.ts');
  const result = spawnSync('npx', ['openapi-typescript', '../api/openapi.json', '-o', out], { stdio: 'inherit' });
  if (result.status !== 0) process.exit(result.status ?? 1);
  const [expected, actual] = await Promise.all([
    readFile(out),
    readFile(process.env.SC_UI_TYPES_FILE ?? 'src/api/types.ts'),
  ]);
  if (!expected.equals(actual)) { console.error('Generated API types are stale'); process.exitCode = 1; }
} finally { await rm(dir, { recursive: true, force: true }); }
