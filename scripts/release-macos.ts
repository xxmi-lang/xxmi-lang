/**
 * Adds the macOS files to a GitHub release that release.yml has published. They are built on the
 * maintainer's Mac because GitHub's macOS runners stall (docs/10-dotnet.md "Releasing").
 *
 *   pnpm release:macos --tag v1.2.3 [--dry-run]
 *
 * Uploads both macOS zips, CI's .vsix with the macOS binaries added, and the updated SHA256SUMS,
 * then updates the checksum table in the release notes. Re-running replaces the same files.
 * Everything is written to dist/release-macos; the files to upload are in its upload/ folder.
 */
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  type Checksums,
  formatChecksums,
  mergeChecksums,
  parseChecksums,
  sha256,
} from './checksums.ts';
import { MACOS_TARGETS, type ReleaseTarget, targetName } from './platforms.ts';
import { USAGE, parseReleaseArgs } from './release-macos/args.ts';
import { buildBinaries } from './release-macos/build.ts';
import {
  checkAuthenticated,
  describe,
  downloadAssets,
  editNotesCommand,
  publish,
  tagCommit,
  uploadCommand,
  viewRelease,
} from './release-macos/github.ts';
import {
  type Release,
  checkCheckout,
  checkHost,
  checkRelease,
  checkVsix,
} from './release-macos/guards.ts';
import { replaceChecksumSection } from './release-macos/notes.ts';
import { REPO, capture, run } from './release-macos/shell.ts';
import { canRun, smokeBinary, smokeZip } from './release-macos/smoke.ts';
import { addMacBinaries, hasMacBinaries, readEntries } from './release-macos/vsix.ts';

const SUMS = 'SHA256SUMS';
const OUT = join(REPO, 'dist/release-macos');
const DOWNLOAD = join(OUT, 'download');
const WORK = join(OUT, 'work');
const UPLOAD = join(OUT, 'upload');

/** Checks everything that can stop the release, before anything is built. */
function checkedRelease(tag: string, vsixName: string): Release {
  checkHost(process.platform);
  if (!existsSync(join(REPO, 'node_modules'))) throw new Error('run pnpm install first');
  checkAuthenticated();

  const commit = tagCommit(tag);
  const release = viewRelease(tag);
  checkRelease(tag, release, [vsixName, SUMS]);

  checkCheckout(tag, {
    head: capture('git', ['rev-parse', 'HEAD']),
    tagCommit: commit,
    changes: capture('git', ['status', '--porcelain']),
    version: capture('node', ['scripts/check-version.ts']),
  });
  return release;
}

function resetOutput(): void {
  rmSync(OUT, { recursive: true, force: true });
  for (const dir of [DOWNLOAD, WORK, UPLOAD]) mkdirSync(dir, { recursive: true });
}

function readChecksums(dir: string): Checksums {
  return parseChecksums(readFileSync(join(dir, SUMS), 'utf8'));
}

function downloadVerified(tag: string, release: Release, vsixName: string): void {
  downloadAssets(tag, [vsixName, SUMS], DOWNLOAD);
  const vsix = join(DOWNLOAD, vsixName);

  const warning = checkVsix({
    name: vsixName,
    hash: sha256(vsix),
    listedHash: readChecksums(DOWNLOAD).get(vsixName),
    digest: release.assets.find((asset) => asset.name === vsixName)?.digest,
    hasMacBinaries: hasMacBinaries(readEntries(vsix)),
  });
  if (warning) console.warn(`warning: ${warning}`);
}

function bundle(version: string, vsixName: string): void {
  const vsix = join(WORK, vsixName);
  addMacBinaries(join(DOWNLOAD, vsixName), vsix, WORK);

  run('node', [
    ...['scripts/bundle-release.ts', '--version', version],
    ...['--target', MACOS_TARGETS.map(targetName).join(',')],
    ...['--vsix', vsix, '--out', UPLOAD],
  ]);
}

/** bundle-release.ts lists only the files it wrote; the other entries come from the release. */
function mergeReleasedChecksums(): Checksums {
  const merged = mergeChecksums(readChecksums(DOWNLOAD), readChecksums(UPLOAD));
  writeFileSync(join(UPLOAD, SUMS), formatChecksums(merged));
  return merged;
}

function writeNotes(body: string, checksums: Checksums): string {
  const files = [...checksums.keys()].sort();
  const section = capture('.github/scripts/release_checksums.sh', [UPLOAD, ...files]);

  const path = join(WORK, 'notes.md');
  writeFileSync(path, replaceChecksumSection(body, section));
  return path;
}

function zipPath(version: string, target: ReleaseTarget): string {
  return join(UPLOAD, `xxmi-${version}-${targetName(target)}.zip`);
}

function smokeTest(version: string): void {
  for (const target of MACOS_TARGETS.filter(canRun)) {
    smokeBinary(target);
    smokeZip(zipPath(version, target), join(WORK, targetName(target)), version);
  }
}

/** SHA256SUMS goes last, so it never lists a file that is not there yet. */
function publishCommands(tag: string, version: string, vsixName: string, notes: string) {
  return [
    uploadCommand(
      tag,
      MACOS_TARGETS.map((target) => zipPath(version, target)),
    ),
    uploadCommand(tag, [join(UPLOAD, vsixName)]),
    uploadCommand(tag, [join(UPLOAD, SUMS)]),
    editNotesCommand(tag, notes),
  ];
}

function reportUntested(): void {
  for (const target of MACOS_TARGETS.filter((t) => !canRun(t))) {
    const hint = target.arch === 'x64' ? ' (no Rosetta: softwareupdate --install-rosetta)' : '';
    console.warn(`warning: ${targetName(target)} was built but NOT run on this Mac${hint}`);
  }
}

function main(): void {
  const { tag, dryRun, help } = parseReleaseArgs(process.argv.slice(2));
  if (help) {
    console.log(USAGE);
    return;
  }

  const version = tag.slice(1);
  const vsixName = `xxmi-lang-${version}.vsix`;
  const release = checkedRelease(tag, vsixName);

  resetOutput();
  downloadVerified(tag, release, vsixName);

  buildBinaries();
  bundle(version, vsixName);
  smokeTest(version);

  const notes = writeNotes(release.body, mergeReleasedChecksums());
  const commands = publishCommands(tag, version, vsixName, notes);

  if (dryRun) {
    console.log(`\nDry run, nothing uploaded. The files are in ${UPLOAD}; a real run does:`);
    console.log(describe(commands));
  } else {
    publish(commands);
    console.log(`\n${tag} now has the macOS files`);
  }
  reportUntested();
}

try {
  main();
} catch (error) {
  console.error(`release:macos: ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
}
