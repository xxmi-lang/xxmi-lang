/** The checks release.yml runs on its binaries and zips, for the macOS ones. */
import { spawnSync } from 'node:child_process';
import { accessSync, constants, existsSync } from 'node:fs';
import { join, relative } from 'node:path';
import { type ReleaseTarget, targetName } from '../platforms.ts';
import { REPO, capture, run } from './shell.ts';

const ARCH_NAMES = { x64: 'x86_64', arm64: 'arm64' } as const;

/** Whether this Mac runs the target's binaries: natively, or x64 through Rosetta. */
export function canRun(target: ReleaseTarget): boolean {
  return spawnSync('arch', [`-${ARCH_NAMES[target.arch]}`, '/usr/bin/true']).status === 0;
}

export function smokeBinary(target: ReleaseTarget): void {
  run('scripts/smoke-binary.sh', [targetName(target)]);
}

/** Mirrors the "Run the binaries from the downloaded zip" step of release.yml. */
export function smokeZip(zip: string, unzipped: string, version: string): void {
  run('unzip', ['-q', zip, '-d', unzipped]);
  const xxmi = join(unzipped, 'xxmi');
  const lsp = join(unzipped, 'xxmi-lsp');

  for (const name of ['LICENSE', 'README.txt', 'editors/manifest.json']) {
    if (!existsSync(join(unzipped, name))) throw new Error(`${zip} has no ${name}`);
  }

  for (const program of [xxmi, lsp]) {
    accessSync(program, constants.X_OK);
    const printed = capture(program, ['--version']);
    if (printed !== version) throw new Error(`${program} --version prints ${printed}`);
  }

  run(xxmi, ['lint', 'fixtures/rules/XM201/good.ini']);
  testLsp([lsp, '--stdio']);
  testLsp([xxmi, 'lsp', '--stdio']);
}

function testLsp([program = '', ...args]: string[]): void {
  const command = JSON.stringify([relative(REPO, program), ...args]);
  run('pnpm', ['test:lsp'], { XXMI_LSP_COMMAND: command });
}
