import { capture, commandLine, run } from './shell.ts';
import type { Release } from './guards.ts';

const GITHUB_REPO = 'xxmi-lang/xxmi-lang';

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Runs `gh`; `problem` says what a failure means, and gh's own message follows it. */
function gh(problem: string, args: string[]): string {
  try {
    return capture('gh', args);
  } catch (error) {
    throw new Error(`${problem}\n${messageOf(error)}`, { cause: error });
  }
}

export function checkAuthenticated(): void {
  gh('gh is missing or not logged in; run gh auth login', [
    'auth',
    'status',
    '--hostname',
    'github.com',
  ]);
}

/** The commit on GitHub, not the local tag, which may be missing or stale. */
export function tagCommit(tag: string): string {
  return gh(`cannot find the tag ${tag} on GitHub`, [
    'api',
    `repos/${GITHUB_REPO}/commits/refs/tags/${tag}`,
    '--jq',
    '.sha',
  ]);
}

function viewFields(tag: string, fields: string): unknown {
  const json = gh(`cannot find a GitHub release for ${tag}; wait for release.yml to publish it`, [
    ...['release', 'view', tag, '--repo', GITHUB_REPO],
    ...['--json', fields],
  ]);
  return JSON.parse(json);
}

export function viewRelease(tag: string): Release {
  return viewFields(tag, 'isDraft,assets') as Release;
}

export function releaseBody(tag: string): string {
  return (viewFields(tag, 'body') as { body: string }).body;
}

export function downloadAssets(tag: string, names: string[], dir: string): void {
  const patterns = names.flatMap((name) => ['--pattern', name]);
  run('gh', ['release', 'download', tag, '--repo', GITHUB_REPO, '--dir', dir, ...patterns]);
}

export function uploadCommand(tag: string, files: string[]): string[] {
  return ['release', 'upload', tag, '--repo', GITHUB_REPO, '--clobber', ...files];
}

export function editNotesCommand(tag: string, notesFile: string): string[] {
  return ['release', 'edit', tag, '--repo', GITHUB_REPO, '--notes-file', notesFile];
}

/**
 * Prints the `gh` commands, then runs them in order.
 * They are printed first because an interrupted run prints nothing more:
 * with them, the release can be finished without a rebuild.
 * `refreshNotes` rewrites the notes file right before the edit:
 * someone may have changed the release notes since it was written.
 */
export function publish(uploads: string[][], editNotes: string[], refreshNotes: () => void): void {
  const commands = [...uploads, editNotes];
  console.log('\nIf this stops before the end, run all of these commands, in order:');
  console.log(`${describe(commands)}\n`);

  try {
    for (const command of commands) {
      if (command === editNotes) refreshNotes();
      run('gh', command);
    }
  } catch (error) {
    throw new Error(
      `${messageOf(error)}\n` +
        'the release is incomplete; finish it with the gh commands printed before the upload',
      { cause: error },
    );
  }
}

export function describe(commands: string[][]): string {
  return commands.map((command) => `  ${commandLine('gh', command)}`).join('\n');
}
