import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';

export const REPO = resolve(import.meta.dirname, '../..');

/** Quotes an argument for a POSIX shell, unless it needs no quotes. */
function shellQuote(arg: string): string {
  if (/^[\w./:,-]+$/.test(arg)) return arg;

  return `'${arg.replaceAll("'", "'\\''")}'`;
}

/** The command as text that can be pasted into a shell. */
export function commandLine(command: string, args: string[]): string {
  return [command, ...args].map(shellQuote).join(' ');
}

/** Runs a command from the repo root, with its output on the terminal. */
export function run(command: string, args: string[], env: Record<string, string> = {}): void {
  console.log(`$ ${commandLine(command, args)}`);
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
