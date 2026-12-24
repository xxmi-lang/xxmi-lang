import { mkdirSync, mkdtempSync } from 'node:fs';
import { join } from 'node:path';

export interface RunDirs {
  download: string;
  work: string;
  upload: string;
}

/**
 * Makes the folders of one run in `<root>/<tag>/<run>`, which no other run writes to:
 * the recovery commands a run printed must keep uploading its own files.
 */
export function createRunDirs(root: string, tag: string): RunDirs {
  const runs = join(root, tag);
  mkdirSync(runs, { recursive: true });

  const started = new Date().toISOString().slice(0, 19).replaceAll(':', '-');
  const run = mkdtempSync(join(runs, `${started}-`));

  const dirs = {
    download: join(run, 'download'),
    work: join(run, 'work'),
    upload: join(run, 'upload'),
  };
  for (const dir of Object.values(dirs)) mkdirSync(dir);

  return dirs;
}
