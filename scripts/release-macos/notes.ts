const SECTION = /## Checksums\r?\n\r?\n(?:\|.*(?:\r?\n|$))+/;

/**
 * Puts the new Checksums section in place of the one release.yml wrote:
 * its .vsix hash is out of date once the macOS binaries are in. Text around the table stays.
 */
export function replaceChecksumSection(body: string, section: string): string {
  const table = `${section.trimEnd()}\n`;
  if (SECTION.test(body)) return body.replace(SECTION, () => table);

  return `${body.trimEnd()}\n\n${table}`;
}
