/** The SHA256SUMS file of a release: one `<sha256>  <file name>` line per asset. */
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

/** File name -> SHA-256, in the order of the file. */
export type Checksums = ReadonlyMap<string, string>;

export function sha256(path: string): string {
  return createHash('sha256').update(readFileSync(path)).digest('hex');
}

export function parseChecksums(text: string): Checksums {
  const lines = text.split('\n').filter((line) => line !== '');

  return new Map(
    lines.map((line) => {
      const [, hash, name] = /^([0-9a-f]{64}) [ *](\S+)$/.exec(line) ?? [];
      if (!hash || !name) throw new Error(`not a SHA256SUMS line: ${line}`);
      return [name, hash];
    }),
  );
}

export function formatChecksums(sums: Checksums): string {
  return [...sums].map(([name, hash]) => `${hash}  ${name}\n`).join('');
}

/** Updated entries go last, which is also where bundle-release.ts puts macOS and the .vsix. */
export function mergeChecksums(released: Checksums, updated: Checksums): Checksums {
  const kept = [...released].filter(([name]) => !updated.has(name));
  return new Map([...kept, ...updated]);
}
