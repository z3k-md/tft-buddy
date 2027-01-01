import { afterAll, expect, setDefaultTimeout, test } from 'bun:test';
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';

// Each release is a dozen programs, started while the other checks keep the machine busy.
setDefaultTimeout(60_000);

const repo = resolve(import.meta.dir, '..');
const made = mkdtempSync(join(tmpdir(), 'tft-buddy-release-script-'));
afterAll(() => rmSync(made, { recursive: true }));

/** Git's own on Windows, where `bash` may be WSL's. */
function bash(): string {
  if (process.platform !== 'win32') return 'bash';
  const git = Bun.spawnSync(['git', '--exec-path']).stdout.toString().trim();
  return resolve(git, '../../../bin/bash.exe');
}

/** A checkout, with its stubs first on the path and no Git settings but its own. */
class Checkout {
  private env: Record<string, string | undefined>;

  constructor(readonly dir: string) {
    const { PATH, Path, ...rest } = process.env;
    this.env = {
      ...rest,
      PATH: [join(dir, 'bin'), PATH ?? Path].join(delimiter),
      GIT_CONFIG_NOSYSTEM: '1',
      GIT_CONFIG_GLOBAL: join(dir, 'gitconfig'),
    };
  }

  git(...args: string[]): string {
    const ran = Bun.spawnSync(['git', ...args], { cwd: this.dir, env: this.env });
    if (ran.exitCode !== 0) throw new Error(`git ${args[0]}: ${ran.stderr}`);
    return ran.stdout.toString().trim();
  }

  write(path: string, ...lines: string[]) {
    writeFileSync(join(this.dir, path), [...lines, ''].join('\n'), { mode: 0o755 });
  }

  stub(name: string, ...lines: string[]) {
    this.write(`bin/${name}`, '#!/usr/bin/env bash', ...lines);
  }

  /** Has the origin turn away a push of any branch this shell test is false for. */
  accept(only: string) {
    this.write('origin/hooks/update', '#!/bin/sh', only);
  }

  /** Releases 0.2.0. Whether the script said it went well. */
  async release(): Promise<boolean> {
    const how = { cwd: this.dir, env: this.env, stderr: 'ignore' } as const;
    return (await Bun.spawn([bash(), 'scripts/release.sh', '0.2.0'], how).exited) === 0;
  }
}

/** One at 0.1.0 whose changelog has 0.2.0, in step with an origin of its own. */
const fresh = new Checkout(join(made, 'fresh'));
for (const folder of ['bin', 'scripts', 'src/panel']) {
  mkdirSync(join(fresh.dir, folder), { recursive: true });
}
for (const file of ['scripts/release.sh', 'scripts/release.ts', 'src/panel/changelog.ts']) {
  cpSync(join(repo, file), join(fresh.dir, file));
}
fresh.write('gitconfig', '[user]', 'name = test', 'email = test@localhost');
fresh.write('Cargo.toml', '[workspace.package]', 'version = "0.1.0"');
fresh.write('Cargo.lock', '0.1.0');
fresh.write('package.json', '{ "version": "0.1.0" }');
fresh.write('CHANGELOG.md', '## 0.2.0', '', '- New');
fresh.write('.gitignore', '/bin', '/origin', '/gitconfig');
fresh.write('scripts/check.sh', '#!/usr/bin/env bash', 'exec check');
fresh.stub('check');
fresh.stub('cargo', 'echo 0.2.0 > Cargo.lock');
fresh.git('init', '-qb', 'develop');
fresh.git('init', '-q', '--bare', 'origin');
fresh.git('remote', 'add', 'origin', './origin');
fresh.git('add', '.');
fresh.git('commit', '-qm', 'first');
fresh.git('push', '-q', 'origin', 'develop');

let copies = 0;
function checkout(): Checkout {
  const copy = new Checkout(join(made, String(++copies)));
  cpSync(fresh.dir, copy.dir, { recursive: true });
  return copy;
}

const RELEASED = 'chore: release 0.2.0\nfirst';

test.concurrent('a release is one commit, on develop and on main', async () => {
  const at = checkout();
  expect(await at.release()).toBe(true);
  for (const branch of ['origin/develop', 'origin/main']) {
    expect(at.git('log', '--format=%s', branch)).toBe(RELEASED);
  }
  expect(at.git('show', 'HEAD:Cargo.lock')).toBe('0.2.0');
  expect(at.git('status', '--porcelain')).toBe('');
});

test.concurrent.each<[string, (at: Checkout) => void]>([
  ['whose lockfile fails', (at) => at.stub('cargo', 'echo half > Cargo.lock', 'exit 1')],
  ['whose checks fail', (at) => at.stub('check', 'exit 1')],
  ['that is interrupted', (at) => at.stub('check', 'kill -TERM $PPID')],
  ['that is refused', (at) => at.accept('false')],
])('a release %s leaves no bump behind', async (_, breaks) => {
  const at = checkout();
  const before = at.git('rev-parse', 'HEAD');
  breaks(at);
  expect(await at.release()).toBe(false);
  expect(at.git('status', '--porcelain')).toBe('');
  expect(at.git('rev-parse', 'HEAD', 'origin/develop')).toBe(`${before}\n${before}`);
});

test.concurrent('a bump that only main refused goes out at the next try', async () => {
  const at = checkout();
  at.accept('[ "$1" != refs/heads/main ]');
  expect(await at.release()).toBe(false);
  expect(at.git('log', '--format=%s', 'origin/develop')).toBe(RELEASED);
  at.accept('true');
  expect(await at.release()).toBe(true);
  expect(at.git('log', '--format=%s', 'origin/main')).toBe(RELEASED);
});
