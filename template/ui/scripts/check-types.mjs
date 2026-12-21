import { spawnSync } from 'node:child_process';
import { realpathSync } from 'node:fs';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

function generate(out) {
  return spawnSync(process.execPath, ['node_modules/openapi-typescript/bin/cli.js', '../api/openapi.json', '-o', out], {
    stdio: 'inherit', timeout: 120_000, killSignal: 'SIGKILL',
  });
}

export async function checkTypes({
  actualFile = process.env.SC_UI_TYPES_FILE ?? 'src/api/types.ts',
  tempRoot = tmpdir(),
  runGenerator = generate,
  report = console.error,
} = {}) {
  let dir;
  try {
    dir = await mkdtemp(join(tempRoot, 'ui-types-'));
    const out = join(dir, 'types.ts');
    const result = await runGenerator(out);
    if (result.status !== 0) {
      report(`API types generator failed: ${result.error?.message ?? `exit ${result.status ?? 'unknown'}`}`);
      return result.status ?? 1;
    }
    const [expected, actual] = await Promise.all([readFile(out), readFile(actualFile)]);
    if (!expected.equals(actual)) {
      report('Generated API types are stale');
      return 1;
    }
    return 0;
  } catch (error) {
    report(`API types check failed: ${error.message}`);
    return 1;
  } finally {
    if (dir) await rm(dir, { recursive: true, force: true });
  }
}

if (process.argv[1] && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = await checkTypes();
}
