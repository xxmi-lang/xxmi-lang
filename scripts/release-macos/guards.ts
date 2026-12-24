/** The conditions for adding macOS files to a release. Each check throws with what to do about it. */

export interface ReleaseAsset {
  name: string;
  /** GitHub's own checksum of the uploaded file, e.g. `sha256:0123…`. */
  digest: string;
}

export interface Release {
  isDraft: boolean;
  body: string;
  assets: ReleaseAsset[];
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
  /** GitHub's digest of the asset. */
  digest: string | undefined;
  hasMacBinaries: boolean;
}

export function checkHost(platform: NodeJS.Platform): void {
  if (platform !== 'darwin') {
    throw new Error(`macOS binaries can only be built on a Mac, and this is ${platform}`);
  }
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
    throw new Error(
      `the GitHub release ${tag} has no ${missing.join(' and no ')}; ` +
        "re-run the publish job of its release.yml run to restore CI's files",
    );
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
 * Returns a warning when the .vsix is accepted without matching SHA256SUMS.
 * SHA256SUMS is uploaded last, so a run that stopped before it leaves a .vsix that already has the
 * macOS binaries next to a SHA256SUMS that still describes CI's. Re-running has to repair that.
 */
export function checkVsix(vsix: DownloadedVsix): string | undefined {
  if (vsix.hash === vsix.listedHash) return undefined;

  if (vsix.hasMacBinaries && vsix.digest === `sha256:${vsix.hash}`) {
    return `${vsix.name} already has macOS binaries but SHA256SUMS is older: finishing an interrupted run`;
  }

  throw new Error(
    `${vsix.name} does not match the release's SHA256SUMS ` +
      `(${vsix.hash}, listed as ${vsix.listedHash ?? 'nothing'})`,
  );
}
