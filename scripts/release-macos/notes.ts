import { writeFileSync } from 'node:fs';
import { releaseBody } from './github.ts';

/** Stops before the line end of the last row, so whatever follows the table is kept as it is. */
const SECTION = /## Checksums\r?\n\r?\n\|.*(?:\r?\n\|.*)*/;

/**
 * Puts the new Checksums section in place of the one release.yml wrote:
 * its .vsix hash is out of date once the macOS binaries are in. Text around the table stays.
 */
export function replaceChecksumSection(body: string, section: string): string {
  const table = section.trimEnd();
  if (SECTION.test(body)) return body.replace(SECTION, () => table);

  return `${body.trimEnd()}\n\n${table}`;
}

/** Writes the notes to publish: the release's current body with the new Checksums section. */
export function writeNotes(tag: string, section: string, path: string): void {
  writeFileSync(path, replaceChecksumSection(releaseBody(tag), section));
}
