import { describe, expect, it } from 'vitest';
import { parseReleaseArgs } from '../../../scripts/release-macos/args.ts';
import {
  type Checkout,
  type DownloadedVsix,
  type Release,
  checkCheckout,
  checkHost,
  checkRelease,
  checkVsix,
} from '../../../scripts/release-macos/guards.ts';
import { replaceChecksumSection } from '../../../scripts/release-macos/notes.ts';
import { MACOS_ENTRIES, checkOnlyMacBinariesChanged } from '../../../scripts/release-macos/vsix.ts';

describe('parseReleaseArgs', () => {
  it('reads the tag and --dry-run', () => {
    expect(parseReleaseArgs(['--tag', 'v1.2.3'])).toMatchObject({ tag: 'v1.2.3', dryRun: false });
    expect(parseReleaseArgs(['--tag', 'v1.2.3', '--dry-run'])).toMatchObject({ dryRun: true });
  });

  it.each([[[]], [['--tag', '1.2.3']], [['--tag', 'main']], [['--tag=--help']]])(
    'rejects %j',
    (args) => {
      expect(() => parseReleaseArgs(args)).toThrow('--tag must be a release tag');
    },
  );

  it('rejects an unknown option', () => {
    expect(() => parseReleaseArgs(['--tag', 'v1.2.3', '--force'])).toThrow('--force');
  });

  it('needs no tag for --help', () => {
    expect(parseReleaseArgs(['--help']).help).toBe(true);
  });
});

describe('checkHost', () => {
  it('accepts only macOS', () => {
    expect(() => {
      checkHost('darwin');
    }).not.toThrow();
    expect(() => {
      checkHost('linux');
    }).toThrow('only be built on a Mac');
  });
});

describe('checkRelease', () => {
  const release: Release = {
    isDraft: false,
    body: '',
    assets: [{ name: 'SHA256SUMS', digest: 'sha256:0' }],
  };

  it('accepts a published release with the needed files', () => {
    expect(() => {
      checkRelease('v1.2.3', release, ['SHA256SUMS']);
    }).not.toThrow();
  });

  it('rejects a draft', () => {
    expect(() => {
      checkRelease('v1.2.3', { ...release, isDraft: true }, []);
    }).toThrow('still a draft');
  });

  it('names a missing file', () => {
    expect(() => {
      checkRelease('v1.2.3', release, ['xxmi-lang-1.2.3.vsix', 'SHA256SUMS']);
    }).toThrow('has no xxmi-lang-1.2.3.vsix;');
  });
});

describe('checkCheckout', () => {
  const checkout: Checkout = { head: 'abc', tagCommit: 'abc', changes: '', version: '1.2.3' };

  it('accepts a clean checkout of the tag', () => {
    expect(() => {
      checkCheckout('v1.2.3', checkout);
    }).not.toThrow();
  });

  it.each([
    [{ head: 'def' }, 'git checkout v1.2.3'],
    [{ changes: '?? new.ts' }, '?? new.ts'],
    [{ version: '1.2.4' }, 'rust/Cargo.toml says 1.2.4'],
  ])('rejects %j', (change, message) => {
    expect(() => {
      checkCheckout('v1.2.3', { ...checkout, ...change });
    }).toThrow(message);
  });
});

describe('checkVsix', () => {
  const vsix: DownloadedVsix = {
    name: 'xxmi-lang-1.2.3.vsix',
    hash: 'aa',
    listedHash: 'aa',
    digest: 'sha256:aa',
    hasMacBinaries: false,
  };

  it('accepts the file SHA256SUMS describes', () => {
    expect(checkVsix(vsix)).toBeUndefined();
  });

  it('accepts its own .vsix from a run that stopped before SHA256SUMS, with a warning', () => {
    const warning = checkVsix({ ...vsix, listedHash: 'bb', hasMacBinaries: true });

    expect(warning).toContain('interrupted run');
  });

  it.each([
    { listedHash: 'bb' },
    { listedHash: undefined },
    { listedHash: 'bb', hasMacBinaries: true, digest: 'sha256:cc' },
  ])('rejects %j', (change) => {
    expect(() => checkVsix({ ...vsix, ...change })).toThrow('does not match');
  });
});

describe('checkOnlyMacBinariesChanged', () => {
  const before = new Map([
    ['extension/package.json', '-rw-r--r-- 01'],
    ['extension/bin/linux-x64/xxmi', '-rwxr-xr-x 02'],
  ]);
  const macBinaries = MACOS_ENTRIES.map((name): [string, string] => [name, '-rwxr-xr-x 03']);
  const after = new Map([...before, ...macBinaries]);

  it('accepts added and replaced macOS binaries', () => {
    const replaced = new Map([...after].map(([k, v]) => [k, v.replace('03', '04')]));

    expect(() => {
      checkOnlyMacBinariesChanged(before, after);
      checkOnlyMacBinariesChanged(after, replaced);
    }).not.toThrow();
  });

  it.each([
    ['extension/bin/linux-x64/xxmi', '-rwxr-xr-x 09'],
    ['extension/bin/linux-x64/xxmi', '-rw-r--r-- 02'],
    ['extension/bin/macos-x64/xxmi', '-rw-r--r-- 03'],
    ['extension/extra', '-rw-r--r-- 05'],
  ])('rejects %s as %s', (name, entry) => {
    expect(() => {
      checkOnlyMacBinariesChanged(before, new Map([...after, [name, entry]]));
    }).toThrow(name);
  });

  it('rejects a lost entry', () => {
    expect(() => {
      checkOnlyMacBinariesChanged(before, new Map(macBinaries));
    }).toThrow('extension/package.json');
  });
});

describe('replaceChecksumSection', () => {
  const section = '## Checksums\n\n| File | SHA-256 |\n|---|---|\n| `new` | `2` |';
  const old = section.replace('new', 'old');

  it('replaces the table and keeps the text around it', () => {
    expect(replaceChecksumSection(`Notes\n\n${old}\n\nThanks\n`, section)).toBe(
      `Notes\n\n${section}\n\nThanks\n`,
    );
  });

  it('replaces a table with CRLF line ends, as the GitHub editor saves it', () => {
    const body = `Notes\n\n${old}`.replaceAll('\n', '\r\n');

    expect(replaceChecksumSection(body, section)).toBe(`Notes\r\n\r\n${section}\n`);
  });

  it('appends the section when there is none', () => {
    expect(replaceChecksumSection('Notes\n', section)).toBe(`Notes\n\n${section}\n`);
  });
});
