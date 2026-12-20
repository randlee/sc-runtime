import { mkdtemp, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const moduleUrl = '../scripts/check-types.mjs';
const { checkTypes } = await import(moduleUrl);

describe('check:types', () => {
  it.each([
    { generated: 'same\n', committed: 'same\n', status: 0, expected: 0, diagnostic: '' },
    { generated: 'new\n', committed: 'old\n', status: 0, expected: 1, diagnostic: 'Generated API types are stale' },
    { generated: '', committed: 'old\n', status: 7, expected: 7, diagnostic: 'generator failed' },
    { generated: '', committed: 'old\n', status: null, expected: 1, diagnostic: 'generator unavailable' },
  ])('compares controlled bytes and cleans up (status $status)', async ({ generated, committed, status, expected, diagnostic }) => {
    const root = await mkdtemp(join(tmpdir(), 'ui-type-unit-'));
    try {
      const file = join(root, 'committed.ts');
      await writeFile(file, committed);
      const messages: string[] = [];
      const result = await checkTypes({
        actualFile: file,
        tempRoot: root,
        report: (message: string) => messages.push(message),
        runGenerator: async (out: string) => {
          if (status === 0) await writeFile(out, generated);
          return { status, error: status === null ? new Error('generator unavailable') : undefined };
        },
      });
      expect(result).toBe(expected);
      expect(messages.join('\n')).toContain(diagnostic);
      if (!diagnostic) expect(messages).toEqual([]);
      expect(await readdir(root)).toEqual(['committed.ts']);
    } finally {
      await rm(root, { recursive: true, force: true });
    }
  });

  it('reports a generator exception and removes its temporary directory', async () => {
    const root = await mkdtemp(join(tmpdir(), 'ui-type-unit-'));
    try {
      const messages: string[] = [];
      const result = await checkTypes({
        tempRoot: root,
        report: (message: string) => messages.push(message),
        runGenerator: async () => { throw new Error('controlled generator error'); },
      });
      expect(result).toBe(1);
      expect(messages).toEqual(['API types check failed: controlled generator error']);
      expect(await readdir(root)).toEqual([]);
    } finally {
      await rm(root, { recursive: true, force: true });
    }
  });

  it('reports an unreadable committed file and removes its temporary directory', async () => {
    const root = await mkdtemp(join(tmpdir(), 'ui-type-unit-'));
    try {
      const messages: string[] = [];
      const result = await checkTypes({
        actualFile: join(root, 'missing.ts'),
        tempRoot: root,
        report: (message: string) => messages.push(message),
        runGenerator: async (out: string) => {
          await writeFile(out, 'generated');
          return { status: 0 };
        },
      });
      expect(result).toBe(1);
      expect(messages.join('\n')).toContain('ENOENT');
      expect(await readdir(root)).toEqual([]);
    } finally {
      await rm(root, { recursive: true, force: true });
    }
  });
});
