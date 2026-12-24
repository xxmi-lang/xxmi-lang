/** The conditions for adding macOS files to a release. Each check throws with what to do about it. */
import { type ReleaseTarget, targetName } from '../platforms.ts';

export interface Release {
  isDraft: boolean;
  body: string;
  assets: { name: string }[];
}

export interface Checkout {
  head: string;
  tagCommit: string;
  /** `git status --porcelain` */
  changes: string;
  /** The version in rust/Cargo.toml. */
  version: string;
}

export interface DownloadedVsix {
  name: string;
  hash: string;
  /** Its entry in the release's SHA256SUMS. */
  listedHash: string | undefined;
}

const RECOVERY =
  'if an earlier run stopped during the upload, finish it with the gh commands it printed; ' +
  "otherwise re-run the publish job of the tag's release.yml run to restore CI's files, " +
  'then run this command again';

export function checkHost(platform: NodeJS.Platform): void {
  if (platform !== 'darwin') {
    throw new Error(`macOS binaries can only be built on a Mac, and this is ${platform}`);
  }
}

/** Every binary is tested before it is uploaded, so this Mac has to run all of them. */
export function checkCanRunAll(notRunnable: readonly ReleaseTarget[]): void {
  if (notRunnable.length === 0) return;

  const names = notRunnable.map(targetName).join(' and ');
  const needsRosetta = notRunnable.some((target) => target.arch === 'x64');
  const hint = needsRosetta ? '; install Rosetta with softwareupdate --install-rosetta' : '';
  throw new Error(`this Mac cannot run the ${names} binaries to test them${hint}`);
}

export function checkRelease(tag: string, release: Release, requiredAssets: string[]): void {
  if (release.isDraft) {
    throw new Error(
      `the GitHub release ${tag} is still a draft; wait for release.yml to publish it`,
    );
  }

  const names = release.assets.map((asset) => asset.name);
  const missing = requiredAssets.filter((name) => !names.includes(name));
  if (missing.length > 0) {
    throw new Error(`the GitHub release ${tag} has no ${missing.join(' and no ')}; ${RECOVERY}`);
  }
}

export function checkCheckout(tag: string, checkout: Checkout): void {
  const { head, tagCommit, changes, version } = checkout;

  if (head !== tagCommit) {
    throw new Error(`HEAD is ${head}, but ${tag} is ${tagCommit}; run git checkout ${tag}`);
  }
  if (changes !== '') {
    throw new Error(`the working tree has changes; commit or remove them first:\n${changes}`);
  }
  if (`v${version}` !== tag) {
    throw new Error(`the tag is ${tag}, but rust/Cargo.toml says ${version}`);
  }
}

/**
 * An interrupted upload can cause a mismatch too, but so can a tampered file:
 * nothing on the release tells them apart, so neither is accepted.
 */
export function checkVsix({ name, hash, listedHash }: DownloadedVsix): void {
  if (hash === listedHash) return;

  throw new Error(
    `${name} does not match the release's SHA256SUMS ` +
      `(${hash}, listed as ${listedHash ?? 'nothing'}); ${RECOVERY}`,
  );
}
