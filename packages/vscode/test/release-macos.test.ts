import { describe, expect, it } from 'vitest';
import { MACOS_TARGETS } from '../../../scripts/platforms.ts';
import { parseReleaseArgs } from '../../../scripts/release-macos/args.ts';
import {
  type Checkout,
  type DownloadedVsix,
  type Release,
  checkCanRunAll,
  checkCheckout,
  checkHost,
  checkRelease,
  checkVsix,
} from '../../../scripts/release-macos/guards.ts';
import { replaceChecksumSection } from '../../../scripts/release-macos/notes.ts';
import { commandLine } from '../../../scripts/release-macos/shell.ts';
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

describe('checkCanRunAll', () => {
  const notRunnable = (arch: string) => MACOS_TARGETS.filter((target) => target.arch === arch);

  it('accepts a Mac that runs every target', () => {
    expect(() => {
      checkCanRunAll([]);
    }).not.toThrow();
  });

  it('stops without Rosetta and says how to install it', () => {
    expect(() => {
      checkCanRunAll(notRunnable('x64'));
    }).toThrow(/cannot run the macos-x64 binaries.*softwareupdate --install-rosetta/);
  });

  it('does not suggest Rosetta to an Intel Mac', () => {
    expect(() => {
      checkCanRunAll(notRunnable('arm64'));
    }).toThrow(/cannot run the macos-arm64 binaries to test them$/);
  });
});

describe('checkRelease', () => {
  const release: Release = {
    isDraft: false,
    assets: [{ name: 'SHA256SUMS' }],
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
    }).toThrow(/has no xxmi-lang-1\.2\.3\.vsix; .*gh commands it printed.*publish job/);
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
  };

  it('accepts the file SHA256SUMS describes', () => {
    expect(() => {
      checkVsix(vsix);
    }).not.toThrow();
  });

  it.each(['bb', undefined])(
    'rejects a file listed as %s and says how to recover',
    (listedHash) => {
      expect(() => {
        checkVsix({ ...vsix, listedHash });
      }).toThrow(/does not match .*gh commands it printed.*publish job/);
    },
  );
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

describe('commandLine', () => {
  it.each([
    ['/repo/dist/a-1.2.3.zip', '/repo/dist/a-1.2.3.zip'],
    ['/my repo/$HOME', "'/my repo/$HOME'"],
    ["/it's", "'/it'\\''s'"],
    ['~/a', "'~/a'"],
    ['', "''"],
  ])('prints the argument %j as %s', (arg, printed) => {
    expect(commandLine('gh', ['--clobber', arg])).toBe(`gh --clobber ${printed}`);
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

    expect(replaceChecksumSection(body, section)).toBe(`Notes\r\n\r\n${section}`);
  });

  it.each(['', '\n', '\r\n', '\n\n'])('keeps the end of the body, %j, as it is', (end) => {
    expect(replaceChecksumSection(`Notes\n\n${old}${end}`, section)).toBe(
      `Notes\n\n${section}${end}`,
    );
  });

  it('appends the section when there is none', () => {
    expect(replaceChecksumSection('Notes\n', section)).toBe(`Notes\n\n${section}`);
  });
});
