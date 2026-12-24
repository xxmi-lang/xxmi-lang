import { describe, expect, it } from 'vitest';
import { formatChecksums, mergeChecksums, parseChecksums } from '../../../scripts/checksums.ts';

const hash = (digit: string): string => digit.repeat(64);

const RELEASED = [
  `${hash('1')}  xxmi-1.0.2-windows-x64.zip`,
  `${hash('2')}  xxmi-1.0.2-linux-x64.zip`,
  `${hash('3')}  xxmi-lang-1.0.2.vsix`,
  '',
].join('\n');

const MACOS = new Map([
  ['xxmi-1.0.2-macos-x64.zip', hash('4')],
  ['xxmi-1.0.2-macos-arm64.zip', hash('5')],
  ['xxmi-lang-1.0.2.vsix', hash('6')],
]);

describe('SHA256SUMS', () => {
  it('round-trips', () => {
    expect(formatChecksums(parseChecksums(RELEASED))).toBe(RELEASED);
  });

  it('rejects a line that is not a checksum', () => {
    expect(() => parseChecksums('Not Found\n')).toThrow('not a SHA256SUMS line');
  });

  it('adds the macOS zips, replaces the .vsix and keeps the rest', () => {
    const merged = mergeChecksums(parseChecksums(RELEASED), MACOS);

    expect([...merged]).toEqual([
      ['xxmi-1.0.2-windows-x64.zip', hash('1')],
      ['xxmi-1.0.2-linux-x64.zip', hash('2')],
      ['xxmi-1.0.2-macos-x64.zip', hash('4')],
      ['xxmi-1.0.2-macos-arm64.zip', hash('5')],
      ['xxmi-lang-1.0.2.vsix', hash('6')],
    ]);
  });

  it('gives the same file when merged again', () => {
    const once = mergeChecksums(parseChecksums(RELEASED), MACOS);

    expect(formatChecksums(mergeChecksums(once, MACOS))).toBe(formatChecksums(once));
  });
});
