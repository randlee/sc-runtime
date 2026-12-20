import { execFile, spawn, type ChildProcess } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';

const execFileAsync = promisify(execFile);
const projectDir = fileURLToPath(new URL('../..', import.meta.url));

export async function startDaemon() {
  const manifest = await readFile(join(projectDir, 'crates/daemon/Cargo.toml'), 'utf8');
  const packageName = manifest.match(/^name\s*=\s*"([^"]+)"/m)?.[1];
  if (!packageName) throw new Error('daemon package name missing');
  await execFileAsync('cargo', ['build', '-p', packageName], { cwd: projectDir, timeout: 600_000 });
  const root = await mkdtemp(join(tmpdir(), 'widget-ui-'));
  const instanceKey = `${packageName.replace(/-daemon$/, '').replaceAll('-', '_').toUpperCase()}__INSTANCE_ROOT`;
  const targetDir = resolve(projectDir, process.env.CARGO_TARGET_DIR ?? 'target');
  const executable = join(targetDir, 'debug', `${packageName}${process.platform === 'win32' ? '.exe' : ''}`);
  const child = spawn(executable, ['--endpoint', 'tcp:127.0.0.1:0'], {
    cwd: projectDir, stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, [instanceKey]: root },
  });
  try {
    const url = await new Promise<string>((done, reject) => {
      let output = '';
      const timer = setTimeout(() => reject(new Error('daemon did not report readiness')), 120_000);
      child.stdout?.setEncoding('utf8');
      child.stdout?.on('data', (chunk: string) => {
        output += chunk;
        const match = output.match(/listening on (http:\/\/[^\s]+)/);
        if (match) { clearTimeout(timer); done(match[1]); }
      });
      child.stderr?.on('data', (chunk: Buffer) => process.stderr.write(chunk));
      child.once('error', error => { clearTimeout(timer); reject(error); });
      child.once('exit', code => { clearTimeout(timer); reject(new Error(`daemon exited before binding (${code}): ${output}`)); });
    });
    return { child, root, url };
  } catch (error) {
    await stopDaemon({ child, root });
    throw error;
  }
}

export async function stopDaemon(daemon: { child: ChildProcess; root: string }) {
  const { child, root } = daemon;
  try {
    if (child.pid && child.exitCode === null && child.signalCode === null) {
      await new Promise<void>((done, reject) => {
        let hardTimer: ReturnType<typeof setTimeout> | undefined;
        const timer = setTimeout(() => {
          child.kill('SIGKILL');
          hardTimer = setTimeout(() => reject(new Error('daemon did not exit after SIGKILL')), 10_000);
        }, 10_000);
        const clear = () => { clearTimeout(timer); if (hardTimer) clearTimeout(hardTimer); };
        child.once('exit', () => { clear(); done(); });
        child.once('error', error => { clear(); reject(error); });
        child.kill('SIGTERM');
      });
    }
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}
