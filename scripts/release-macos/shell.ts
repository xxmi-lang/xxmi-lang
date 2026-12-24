import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';

export const REPO = resolve(import.meta.dirname, '../..');

/** Runs a command from the repo root, with its output on the terminal. */
export function run(command: string, args: string[], env: Record<string, string> = {}): void {
  console.log(`$ ${command} ${args.join(' ')}`);
  execFileSync(command, args, { stdio: 'inherit', cwd: REPO, env: { ...process.env, ...env } });
}

/** A command's trimmed output. The error of a failed command carries its stderr. */
export function capture(command: string, args: string[], cwd = REPO): string {
  return execFileSync(command, args, {
    cwd,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  }).trim();
}
