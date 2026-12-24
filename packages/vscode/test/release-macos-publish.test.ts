import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { editNotesCommand, publish, uploadCommand } from '../../../scripts/release-macos/github.ts';
import { writeNotes } from '../../../scripts/release-macos/notes.ts';
import { createRunDirs } from '../../../scripts/release-macos/run-dirs.ts';

/** Stands in for `gh` and the release it changes. */
const github = vi.hoisted(() => ({
  body: '',
  uploaded: [] as string[],
  onUpload: undefined as ((file: string) => void) | undefined,
}));

vi.mock(import('../../../scripts/release-macos/shell.ts'), async (importOriginal) => ({
  ...(await importOriginal()),
  capture: () => JSON.stringify({ body: github.body }),
  run: (_command: string, args: string[]) => {
    const file = args.at(-1) ?? '';
    if (args[1] === 'edit') {
      github.body = readFileSync(file, 'utf8');
      return;
    }

    github.onUpload?.(file);
    github.uploaded.push(file);
  },
}));

const TAG = 'v1.2.3';
const OLD = '## Checksums\n\n| File | SHA-256 |\n|---|---|\n| `a.vsix` | `1` |';
const NEW = OLD.replace('`1`', '`2`');
const FILES = ['a.zip', 'a.vsix', 'SHA256SUMS'];
const UPLOADS = FILES.map((file) => uploadCommand(TAG, [file]));

const log = vi.spyOn(console, 'log');

/** The `gh` commands printed so far. */
function printedCommands(): string[] {
  const lines = log.mock.calls.flatMap(([text]) => String(text).split('\n'));
  return lines.filter((line) => line.startsWith('  gh '));
}

beforeEach(() => {
  log.mockReset();
  github.uploaded = [];
  github.onUpload = undefined;
});

describe('publish', () => {
  let dir: string;
  let notes: string;

  const refreshNotes = () => {
    writeNotes(TAG, NEW, notes);
  };
  const publishAll = () => {
    publish(UPLOADS, editNotesCommand(TAG, notes), refreshNotes);
  };

  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), 'release-macos-'));
    notes = join(dir, 'notes.md');

    github.body = `Notes\n\n${OLD}\n`;
    refreshNotes();
  });

  afterEach(() => {
    rmSync(dir, { recursive: true, force: true });
  });

  it('uploads in order, then changes only the checksum table', () => {
    publishAll();

    expect(github.uploaded).toEqual(['a.zip', 'a.vsix', 'SHA256SUMS']);
    expect(github.body).toBe(`Notes\n\n${NEW}\n`);
  });

  it('keeps an edit made to the notes during the uploads', () => {
    github.onUpload = () => {
      github.body = `Edited\n\n${OLD}\n\nThanks`;
    };

    publishAll();

    expect(github.body).toBe(`Edited\n\n${NEW}\n\nThanks`);
  });

  it('prints every command once, before the first upload', () => {
    let printedAtFirstUpload: string[] | undefined;
    github.onUpload = () => {
      printedAtFirstUpload ??= printedCommands();
    };

    publishAll();

    expect(printedAtFirstUpload).toEqual([
      ...FILES.map((file) => expect.stringMatching(`release upload .* ${file}$`) as string),
      expect.stringMatching(/release edit .*notes\.md'?$/),
    ]);
    expect(printedCommands()).toEqual(printedAtFirstUpload);
  });

  it('stops at a failed upload and points to the printed commands', () => {
    github.onUpload = (file) => {
      if (file === 'a.vsix') throw new Error('connection lost');
    };

    expect(publishAll).toThrow(/^connection lost\n.*commands printed before the upload$/);
    expect(github.uploaded).toEqual(['a.zip']);
    expect(github.body).toContain(OLD);
  });
});

// The commands are for a POSIX shell, and the command itself runs only on macOS.
describe.skipIf(process.platform === 'win32')('the commands of an interrupted run', () => {
  /** Copies the files it is given to $SENT. */
  const FAKE_GH = 'gh() { for arg; do [ ! -f "$arg" ] || cp "$arg" "$SENT" || exit 1; done; }';

  let dir: string;
  let root: string;
  let sent: string;

  /** Writes every file a run publishes, with `content` telling the runs apart. */
  const startRun = (tag: string, content: string) => {
    const { work, upload } = createRunDirs(root, tag);
    const files = FILES.map((name) => join(upload, name));
    const notes = join(work, 'notes.md');
    for (const file of [...files, notes]) writeFileSync(file, content);

    return { uploads: files.map((file) => uploadCommand(tag, [file])), notes };
  };

  const interruptRun = (tag: string, content: string): string[] => {
    const { uploads, notes } = startRun(tag, content);
    github.onUpload = () => {
      throw new Error('connection lost');
    };

    expect(() => {
      publish(uploads, editNotesCommand(tag, notes), () => undefined);
    }).toThrow('connection lost');
    return printedCommands();
  };

  const runInShell = (commands: string[]) => {
    execFileSync('sh', ['-c', [FAKE_GH, ...commands].join('\n')], {
      env: { ...process.env, SENT: sent },
    });
  };

  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), 'release-macos-'));
    root = join(dir, "it's a $HOME");
    sent = join(dir, 'sent');
    mkdirSync(sent);
  });

  afterEach(() => {
    rmSync(dir, { recursive: true, force: true });
  });

  it.each([
    ['a run for another tag', 'v1.2.4'],
    ['a failed re-run for the same tag', TAG],
  ])('upload its own files after %s', (_later, laterTag) => {
    const commands = interruptRun(TAG, 'first run');
    startRun(laterTag, 'later run');

    runInShell(commands);

    const contents = readdirSync(sent).map((name) => [
      name,
      readFileSync(join(sent, name), 'utf8'),
    ]);
    expect(Object.fromEntries(contents)).toEqual(
      Object.fromEntries([...FILES, 'notes.md'].map((name) => [name, 'first run'])),
    );
  });
});
