import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { editNotesCommand, publish, uploadCommand } from '../../../scripts/release-macos/github.ts';
import { writeNotes } from '../../../scripts/release-macos/notes.ts';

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
const UPLOADS = ['a.zip', 'a.vsix', 'SHA256SUMS'].map((file) => uploadCommand(TAG, [file]));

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
    github.uploaded = [];
    github.onUpload = undefined;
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

  it('prints the commands still to run when an upload fails', () => {
    github.onUpload = (file) => {
      if (file === 'a.vsix') throw new Error('connection lost');
    };

    expect(publishAll).toThrow(/a\.vsix\n.*SHA256SUMS\n.*release edit .*notes\.md$/);
    expect(publishAll).not.toThrow(/a\.zip/);
    expect(github.body).toContain(OLD);
  });
});
