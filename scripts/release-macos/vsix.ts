/** Adds the macOS binaries to the .vsix CI built, leaving every other entry as it is. */
import { chmodSync, copyFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { MACOS_TARGETS, type ReleaseTarget, targetName } from '../platforms.ts';
import { binaryPath } from './build.ts';
import { capture } from './shell.ts';

const EXECUTABLE = '-rwxr-xr-x';

/** Where stage-binaries.ts puts a target's binary, as a path in the .vsix. */
function entryName(target: ReleaseTarget): string {
  return `extension/bin/${targetName(target)}/xxmi`;
}

export const MACOS_ENTRIES: readonly string[] = MACOS_TARGETS.map(entryName);

/** Entry name -> its mode and CRC-32, e.g. `-rw-r--r-- 9fe5bdd7`. */
export type ZipEntries = ReadonlyMap<string, string>;

export function readEntries(zip: string): ZipEntries {
  const modes = capture('unzip', ['-Z', zip]).matchAll(/^(\S{10}) .* \d\d:\d\d (.+)$/gm);
  const crcs = capture('unzip', ['-v', zip]).matchAll(/ \d\d:\d\d ([0-9a-f]{8}) {2}(.+)$/gm);
  const crcByName = new Map([...crcs].map(([, crc, name]) => [name, crc]));

  return new Map([...modes].map(([, mode, name = '']) => [name, `${mode} ${crcByName.get(name)}`]));
}

export function hasMacBinaries(entries: ZipEntries): boolean {
  return MACOS_ENTRIES.every((name) => entries.has(name));
}

/** Throws unless `after` is `before` plus executable macOS binaries. */
export function checkOnlyMacBinariesChanged(before: ZipEntries, after: ZipEntries): void {
  const expected = new Set([...before.keys(), ...MACOS_ENTRIES]);
  const unexpected = [...after.keys()].filter((name) => !expected.has(name));

  const changed = [...before].filter(
    ([name, entry]) => !MACOS_ENTRIES.includes(name) && after.get(name) !== entry,
  );
  const notExecutable = MACOS_ENTRIES.filter((name) => !after.get(name)?.startsWith(EXECUTABLE));

  const wrong = [...unexpected, ...changed.map(([name]) => name), ...notExecutable];
  if (wrong.length > 0) throw new Error(`the new .vsix has wrong entries: ${wrong.join(', ')}`);
}

export function addMacBinaries(source: string, dest: string, stage: string): void {
  copyFileSync(source, dest);

  for (const target of MACOS_TARGETS) {
    const file = join(stage, entryName(target));
    mkdirSync(dirname(file), { recursive: true });
    copyFileSync(binaryPath(target), file);
    chmodSync(file, 0o755);
  }

  // zip copies the entries it does not replace as they are, without recompressing them.
  capture('zip', ['-X', '-q', dest, ...MACOS_ENTRIES], stage);
  capture('unzip', ['-t', dest]);
  checkOnlyMacBinariesChanged(readEntries(source), readEntries(dest));
}
