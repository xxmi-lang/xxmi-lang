import { readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { MACOS_TARGETS, type ReleaseTarget, releaseBinaryName, targetName } from '../platforms.ts';
import { REPO, run } from './shell.ts';

export function binaryPath(target: ReleaseTarget): string {
  return join(REPO, 'dist/bin', releaseBinaryName(target));
}

/** The toolchain CI installs. rustup would not find the file from the repo root, where cargo runs. */
function pinnedToolchain(): string {
  const toml = readFileSync(join(REPO, 'rust/rust-toolchain.toml'), 'utf8');
  const channel = /^channel = "([^"]+)"/m.exec(toml)?.[1];
  if (!channel) throw new Error('no channel in rust/rust-toolchain.toml');
  return channel;
}

/** Panic messages carry source paths, which on a personal Mac start with the user's name. */
function checkNoHomePath(target: ReleaseTarget): void {
  const path = binaryPath(target);
  if (readFileSync(path).includes(homedir())) {
    throw new Error(`${path} contains the path ${homedir()}, which must not be published`);
  }
}

export function buildBinaries(): void {
  const toolchain = pinnedToolchain();
  const triples = MACOS_TARGETS.map((t) => t.triple).join(',');
  const targets = MACOS_TARGETS.map(targetName).join(',');

  run('rustup', [
    ...['toolchain', 'install', toolchain, '--profile', 'minimal'],
    ...['--no-self-update', '--target', triples],
  ]);

  run('node', ['scripts/build-binaries.ts', '--target', targets], {
    RUSTUP_TOOLCHAIN: toolchain,
    // Unlike RUSTFLAGS, this form allows a space in the path.
    CARGO_ENCODED_RUSTFLAGS: `--remap-path-prefix=${homedir()}=~`,
  });

  MACOS_TARGETS.forEach(checkNoHomePath);
}
