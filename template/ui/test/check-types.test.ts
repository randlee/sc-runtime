import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { describe, expect, it } from 'vitest';

describe('check:types', () => {
  it('accepts committed generated types and rejects a changed copy', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'ui-type-drift-'));
    try {
      const file = join(directory, 'types.ts');
      const original = await readFile('src/api/types.ts', 'utf8');
      await writeFile(file, original);
      const command = () => spawnSync('node', ['scripts/check-types.mjs'], {
        encoding: 'utf8', env: { ...process.env, SC_UI_TYPES_FILE: file },
      });
      expect(command().status).toBe(0);
      await writeFile(file, `${original}\n// planted drift\n`);
      expect(command().status).toBe(1);
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });
});
