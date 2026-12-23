//! The indexer against local git remotes: `insteadOf` points the GitHub URLs at them,
//! so a pass runs the real `ls-remote`, `fetch` and `archive` without a network.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use xxmi_mcp::catalog::Catalog;
use xxmi_mcp::exec::GitCommand;
use xxmi_mcp::indexer::{IndexerOptions, PollingIndexer};
use xxmi_mcp::logger::Logger;
use xxmi_mcp::repos::{TRACKED_REPOS, TrackedRepo, dll_repo, find_repo};
use xxmi_mcp::selection::SelectionLimits;
use xxmi_mcp::spec_build::{SpecBuilder, builder_id};
use xxmi_mcp::spec_store::VolumeSpecs;
use xxmi_mcp::store::Store;
use xxmi_mcp::upstream::GitSources;
use xxmi_mcp::upstream::releases::{ReleaseInfo, ReleaseLookup, ReleaseMeta};

const FORK_COMMAND_LIST: &str = "Graphics/DirectX11/Commands/CommandList.cpp";
const FORK_INI_PARSER: &str = "Script/Ini/IniParser.cpp";
const FORK_THIRD_PARTY: &str = "ThirdPartyLibs/zlib/zlib.h";

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn remote_path(root: &Path, repo: &TrackedRepo) -> PathBuf {
    root.join(repo.owner).join(format!("{}.git", repo.name))
}

fn work_path(root: &Path, repo: &TrackedRepo) -> PathBuf {
    root.join("work").join(repo.owner).join(repo.name)
}

/// A bare remote with one commit on its default branch `main`, tagged `v1.0`.
/// A repo with a pinned branch gets that one too, and its work tree stays on it.
fn make_remote(root: &Path, repo: &TrackedRepo) {
    let work = work_path(root, repo);
    let content = work.join(repo.package_dir.unwrap_or_default());
    std::fs::create_dir_all(&content).unwrap();
    git(&work, &["init", "-q", "-b", "main"]);
    std::fs::write(content.join("d3dx.ini"), "[Constants]\n").unwrap();
    commit_all(&work, "first");
    git(&work, &["tag", "v1.0"]);

    let bare = remote_path(root, repo);
    std::fs::create_dir_all(bare.parent().unwrap()).unwrap();
    git(
        &work,
        &["clone", "-q", "--bare", ".", bare.to_str().unwrap()],
    );

    if let Some(branch) = repo.branch {
        push_fork_branch(root, repo, branch);
    }
}

fn push_fork_branch(root: &Path, repo: &TrackedRepo, branch: &str) {
    let work = work_path(root, repo);
    git(&work, &["checkout", "-q", "-b", branch]);

    for path in [FORK_COMMAND_LIST, FORK_INI_PARSER, FORK_THIRD_PARTY] {
        let file = work.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "// source\n").unwrap();
    }
    push_work(root, repo, "reorganize");
}

/// Commits the work tree of `repo` and pushes the branch it is on; returns the commit.
fn push_work(root: &Path, repo: &TrackedRepo, message: &str) -> String {
    let work = work_path(root, repo);
    let sha = commit_all(&work, message);

    let remote = remote_path(root, repo);
    git(&work, &["push", "-q", remote.to_str().unwrap(), "HEAD"]);
    sha
}

fn commit_all(work: &Path, message: &str) -> String {
    git(work, &["add", "-A"]);
    git(work, &["commit", "-q", "-m", message]);
    git(work, &["rev-parse", "HEAD"])
}

struct OneRelease;

impl ReleaseLookup for OneRelease {
    async fn releases(&self, _repo: &'static TrackedRepo) -> Result<Vec<ReleaseInfo>, String> {
        Ok(vec![ReleaseInfo {
            tag: "v1.0".into(),
            meta: ReleaseMeta {
                name: Some("One".into()),
                prerelease: false,
                draft: false,
                published_at: Some("2026-01-01T00:00:00Z".into()),
            },
        }])
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    store: Store,
    root: PathBuf,
    catalog: Arc<Catalog>,
    specs: Arc<VolumeSpecs>,
    indexer: PollingIndexer<OneRelease>,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("remotes");
    for repo in &TRACKED_REPOS {
        make_remote(&root, repo);
    }

    let store = Store::new(dir.path().join("data"));
    let volume = store.clone();
    store.init().await.unwrap();
    let catalog = Arc::new(Catalog::load(store.clone()).await);
    let specs = Arc::new(VolumeSpecs::new(
        store.clone(),
        catalog.clone(),
        builder_id(),
    ));
    let rewrite = format!("url.{}/.insteadOf=https://github.com/", root.display());
    let git = GitCommand::new("git", &["-c", &rewrite]);
    let logger = Logger { quiet: true };
    let options = IndexerOptions {
        sources: GitSources::new(store.data_dir.clone(), git, logger),
        store,
        catalog: catalog.clone(),
        logger,
        limits: SelectionLimits {
            releases: 3,
            prereleases: 1,
        },
        git_cache_max_mb: 1024,
        poll_interval_min: 0,
        specs: specs.clone(),
        spec_builder: SpecBuilder::with(|_| Err("stub".into()), Duration::from_secs(5)),
    };
    let indexer = PollingIndexer::new(options, OneRelease);
    Fixture {
        _dir: dir,
        store: volume,
        root,
        catalog,
        specs,
        indexer,
    }
}

#[tokio::test]
async fn a_pass_indexes_heads_and_tags_then_idles() {
    let f = fixture().await;

    let first = f.indexer.run_once().await;

    assert!(first.errors.is_empty(), "{:?}", first.errors);
    assert!(f.catalog.ready());
    assert!(
        first
            .published
            .contains(&"leotorrez/ZZMI-Package@main".to_string())
    );
    let dll = f.catalog.repo_state(dll_repo()).unwrap();
    assert_eq!(dll.tags.len(), 1);
    assert_eq!(dll.tags[0].kind, "release");
    assert_eq!(dll.tags[0].tag.as_deref(), Some("v1.0"));
    assert!(
        f.specs.has_current(&dll.branch.sha).await,
        "the stubbed build is recorded as failed"
    );

    let second = f.indexer.run_once().await;
    assert!(second.published.is_empty(), "{:?}", second.published);
}

fn push_commit(f: &Fixture, repo: &TrackedRepo, name: &str) -> String {
    std::fs::write(work_path(&f.root, repo).join(name), "x").unwrap();
    push_work(&f.root, repo, name)
}

#[tokio::test]
async fn a_new_commit_is_published_and_the_old_one_pruned_a_pass_later() {
    let f = fixture().await;
    f.indexer.run_once().await;

    let middle = push_commit(&f, dll_repo(), "second");
    let moved = f.indexer.run_once().await;
    assert_eq!(f.catalog.repo_state(dll_repo()).unwrap().branch.sha, middle);
    assert!(
        moved
            .published
            .contains(&"SpectrumQT/XXMI-Libs-Package@main".to_string())
    );
    assert!(f.store.has_checkout(dll_repo(), &middle));

    let last = push_commit(&f, dll_repo(), "third");
    f.indexer.run_once().await;
    assert!(
        f.store.has_checkout(dll_repo(), &middle),
        "readers may still use it for one pass"
    );
    f.indexer.run_once().await;

    assert!(!f.store.has_checkout(dll_repo(), &middle));
    assert!(f.store.has_checkout(dll_repo(), &last));
}

#[tokio::test]
async fn an_unreachable_remote_is_an_error_not_a_crash() {
    let f = fixture().await;
    std::fs::remove_dir_all(remote_path(&f.root, dll_repo())).unwrap();

    let result = f.indexer.run_once().await;

    assert!(
        result
            .errors
            .iter()
            .any(|e| e.starts_with("SpectrumQT/XXMI-Libs-Package"))
    );
    assert!(!f.catalog.ready());
}

fn fork_repo() -> &'static TrackedRepo {
    find_repo("dll-fork").unwrap()
}

#[tokio::test]
async fn the_dll_fork_is_indexed_at_its_branch_next_to_upstream() {
    let f = fixture().await;

    f.indexer.run_once().await;

    let fork = f.catalog.repo_state(fork_repo()).unwrap();
    let upstream = f.catalog.repo_state(dll_repo()).unwrap();
    assert_eq!(fork.branch.name, "refactor/dev");
    assert_eq!(upstream.branch.name, "main");
    assert_ne!(fork.branch.sha, upstream.branch.sha);
    assert!(fork.tags.is_empty(), "the fork is head-only");

    let fork_dir = f.store.checkout_dir(fork_repo(), &fork.branch.sha);
    let upstream_dir = f.store.checkout_dir(dll_repo(), &upstream.branch.sha);
    assert!(fork_dir.join(FORK_COMMAND_LIST).is_file());
    assert!(fork_dir.join(FORK_INI_PARSER).is_file());
    assert!(!fork_dir.join(FORK_THIRD_PARTY).exists());
    assert!(upstream_dir.join("d3dx.ini").is_file());
    assert!(!upstream_dir.join(FORK_COMMAND_LIST).exists());
}

#[tokio::test]
async fn a_refresh_follows_the_forks_branch_and_leaves_upstream_alone() {
    let f = fixture().await;
    f.indexer.run_once().await;
    let upstream = f.catalog.repo_state(dll_repo()).unwrap().branch.sha;

    let pushed = push_commit(&f, fork_repo(), "second");
    let moved = f.indexer.run_once().await;

    assert_eq!(moved.published, ["Satan1c/XXMI-Libs-Package@refactor/dev"]);
    assert_eq!(
        f.catalog.repo_state(fork_repo()).unwrap().branch.sha,
        pushed
    );
    assert_eq!(
        f.catalog.repo_state(dll_repo()).unwrap().branch.sha,
        upstream
    );
}

#[tokio::test]
async fn a_missing_fork_branch_is_an_error_that_does_not_block_readiness() {
    let f = fixture().await;
    let remote = remote_path(&f.root, fork_repo());
    git(&remote, &["branch", "-q", "-D", "refactor/dev"]);

    let result = f.indexer.run_once().await;

    assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
    assert!(result.errors[0].contains("remote has no branch refactor/dev"));
    assert!(f.catalog.repo_state(fork_repo()).is_none());
    assert!(f.catalog.ready());
}
