import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const dir = mkdtempSync(join(tmpdir(), 'ui-types-'));
try {
  const out = join(dir, 'types.ts');
  const args = ['exec', '--no-install', '--', 'openapi-typescript', '../api/openapi.json', '-o', out];
  const npm = process.env.npm_execpath;
  const result = spawnSync(npm ? process.execPath : 'npm', npm ? [npm, ...args] : args, {
    stdio: 'inherit', timeout: 120_000, killSignal: 'SIGKILL',
  });
  if (result.status !== 0) {
    console.error(`API types generator failed: ${result.error?.message ?? `exit ${result.status ?? 'unknown'}`}`);
    process.exitCode = result.status ?? 1;
  } else if (!readFileSync(out).equals(readFileSync(process.env.SC_UI_TYPES_FILE ?? 'src/api/types.ts'))) {
    console.error('Generated API types are stale');
    process.exitCode = 1;
  }
} finally {
  rmSync(dir, { recursive: true, force: true });
}
