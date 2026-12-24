import { REPO, capture, run } from './shell.ts';
import type { Release } from './guards.ts';

const GITHUB_REPO = 'xxmi-lang/xxmi-lang';

/** Runs `gh`; `problem` says what a failure means, and gh's own message follows it. */
function gh(problem: string, args: string[]): string {
  try {
    return capture('gh', args);
  } catch (error) {
    throw new Error(`${problem}\n${error instanceof Error ? error.message : String(error)}`, {
      cause: error,
    });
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

export function viewRelease(tag: string): Release {
  const json = gh(`cannot find a GitHub release for ${tag}; wait for release.yml to publish it`, [
    ...['release', 'view', tag, '--repo', GITHUB_REPO],
    ...['--json', 'isDraft,body,assets'],
  ]);
  return JSON.parse(json) as Release;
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

/** Runs the `gh` commands in order. A failure lists the ones still to run, so nothing is rebuilt. */
export function publish(commands: string[][]): void {
  for (const [index, command] of commands.entries()) {
    try {
      run('gh', command);
    } catch (error) {
      throw new Error(
        `the release is incomplete; finish it from ${REPO} with:\n${describe(commands.slice(index))}`,
        { cause: error },
      );
    }
  }
}

export function describe(commands: string[][]): string {
  return commands.map((command) => `  gh ${command.join(' ')}`).join('\n');
}
