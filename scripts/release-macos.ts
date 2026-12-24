/**
 * Adds the macOS files to a GitHub release that release.yml has published.
 * They are built on the maintainer's Mac because GitHub's macOS runners stall
 * (docs/10-dotnet.md "Releasing").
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
  checkCanRunAll,
  checkCheckout,
  checkHost,
  checkRelease,
  checkVsix,
} from './release-macos/guards.ts';
import { writeNotes } from './release-macos/notes.ts';
import { REPO, capture, run } from './release-macos/shell.ts';
import { canRun, smokeBinary, smokeZip } from './release-macos/smoke.ts';
import { addMacBinaries } from './release-macos/vsix.ts';

const SUMS = 'SHA256SUMS';
const OUT = join(REPO, 'dist/release-macos');
const DOWNLOAD = join(OUT, 'download');
const WORK = join(OUT, 'work');
const UPLOAD = join(OUT, 'upload');

/** Checks everything that can stop the release, before anything is built. */
function checkBeforeBuild(tag: string, vsixName: string): void {
  checkHost(process.platform);
  checkCanRunAll(MACOS_TARGETS.filter((target) => !canRun(target)));
  if (!existsSync(join(REPO, 'node_modules'))) throw new Error('run pnpm install first');
  checkAuthenticated();

  const commit = tagCommit(tag);
  checkRelease(tag, viewRelease(tag), [vsixName, SUMS]);

  checkCheckout(tag, {
    head: capture('git', ['rev-parse', 'HEAD']),
    tagCommit: commit,
    changes: capture('git', ['status', '--porcelain']),
    version: capture('node', ['scripts/check-version.ts']),
  });
}

function emptyDirs(...dirs: string[]): void {
  for (const dir of dirs) {
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(dir, { recursive: true });
  }
}

function readChecksums(dir: string): Checksums {
  return parseChecksums(readFileSync(join(dir, SUMS), 'utf8'));
}

function downloadVerified(tag: string, vsixName: string): void {
  emptyDirs(DOWNLOAD);
  downloadAssets(tag, [vsixName, SUMS], DOWNLOAD);

  checkVsix({
    name: vsixName,
    hash: sha256(join(DOWNLOAD, vsixName)),
    listedHash: readChecksums(DOWNLOAD).get(vsixName),
  });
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

function checksumSection(checksums: Checksums): string {
  const files = [...checksums.keys()].sort();
  return capture('.github/scripts/release_checksums.sh', [UPLOAD, ...files]);
}

function zipPath(version: string, target: ReleaseTarget): string {
  return join(UPLOAD, `xxmi-${version}-${targetName(target)}.zip`);
}

function smokeTest(version: string): void {
  for (const target of MACOS_TARGETS) {
    smokeBinary(target);
    smokeZip(zipPath(version, target), join(WORK, targetName(target)), version);
  }
}

/** SHA256SUMS goes last, so it never lists a file that is not there yet. */
function uploadCommands(tag: string, version: string, vsixName: string): string[][] {
  return [
    uploadCommand(
      tag,
      MACOS_TARGETS.map((target) => zipPath(version, target)),
    ),
    uploadCommand(tag, [join(UPLOAD, vsixName)]),
    uploadCommand(tag, [join(UPLOAD, SUMS)]),
  ];
}

function finish(tag: string, uploads: string[][], section: string, dryRun: boolean): void {
  const notes = join(WORK, 'notes.md');
  const editNotes = editNotesCommand(tag, notes);
  const refreshNotes = () => {
    writeNotes(tag, section, notes);
  };

  // Also written before the uploads: the commands printed after a failed one need the file.
  refreshNotes();

  if (dryRun) {
    console.log(`\nDry run, nothing uploaded. The files are in ${UPLOAD}; a real run does:`);
    console.log(describe([...uploads, editNotes]));
    return;
  }

  publish(uploads, editNotes, refreshNotes);
  console.log(`\n${tag} now has the macOS files`);
}

function main(): void {
  const { tag, dryRun, help } = parseReleaseArgs(process.argv.slice(2));
  if (help) {
    console.log(USAGE);
    return;
  }

  const version = tag.slice(1);
  const vsixName = `xxmi-lang-${version}.vsix`;

  checkBeforeBuild(tag, vsixName);
  downloadVerified(tag, vsixName);

  // Only now: after a failed check, the commands an interrupted run printed still need its files.
  emptyDirs(WORK, UPLOAD);
  buildBinaries();
  bundle(version, vsixName);
  smokeTest(version);

  const section = checksumSection(mergeReleasedChecksums());
  finish(tag, uploadCommands(tag, version, vsixName), section, dryRun);
}

try {
  main();
} catch (error) {
  console.error(`release:macos: ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
}
