import { parseArgs } from 'node:util';

export const USAGE = `Usage: pnpm release:macos --tag vX.Y.Z [--dry-run]

Builds the macOS binaries on this Mac and adds them to the published GitHub release.

  --tag vX.Y.Z   the release to complete; HEAD must be this tag's commit
  --dry-run      do everything except the upload, and print what would be uploaded
`;

export interface ReleaseArgs {
  tag: string;
  dryRun: boolean;
  help: boolean;
}

export function parseReleaseArgs(args: string[]): ReleaseArgs {
  const { values } = parseArgs({
    args,
    options: {
      tag: { type: 'string' },
      'dry-run': { type: 'boolean', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
  });
  const tag = values.tag ?? '';

  if (!values.help && !/^v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(tag)) {
    throw new Error(`--tag must be a release tag like v1.2.3${tag && `, not ${tag}`}\n\n${USAGE}`);
  }

  return { tag, dryRun: values['dry-run'], help: values.help };
}
