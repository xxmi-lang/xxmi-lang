//! The repositories the server tracks. The allowlist is code, not input:
//! the server never fetches a repository that isn't listed here
//! (docs/06-mcp-server.md "Security and limits").

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoRole {
    Dll,
    Package,
    Tools,
    /// bo3b/3Dmigoto, indexed at its head only and not offered by package or library tools.
    Baseline,
    /// The maintainer's reorganized DLL branch, to read and search next to `Dll`.
    /// Specs and `find_implementation` stay on `Dll`.
    DllFork,
}

impl RepoRole {
    pub fn as_str(self) -> &'static str {
        match self {
            RepoRole::Dll => "dll",
            RepoRole::Package => "package",
            RepoRole::Tools => "tools",
            RepoRole::Baseline => "baseline",
            RepoRole::DllFork => "dll-fork",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct TrackedRepo {
    pub alias: &'static str,
    pub owner: &'static str,
    pub name: &'static str,
    /// The branch to serve; `None` is the remote's default branch.
    pub branch: Option<&'static str>,
    pub role: RepoRole,
    /// Package repos: the game profile this package belongs to.
    pub game: Option<&'static str>,
    /// Package repos: the folder inside the repository that holds `d3dx.ini`.
    pub package_dir: Option<&'static str>,
    /// Lowercase top-level folders kept next to the root files; `None` keeps all.
    /// The spec extractor reads `directx11`, `d3dcompiler` and `injector`.
    pub dirs: Option<&'static [&'static str]>,
}

impl TrackedRepo {
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    /// Folder name under the data volume, safe on every file system.
    pub fn dir_name(&self) -> String {
        format!("{}__{}", self.owner, self.name)
    }
}

/// The git remote of a tracked repo.
pub fn repo_url(repo: &TrackedRepo) -> String {
    format!("https://github.com/{}.git", repo.full_name())
}

pub static TRACKED_REPOS: [TrackedRepo; 5] = [
    TrackedRepo {
        alias: "dll",
        owner: "SpectrumQT",
        name: "XXMI-Libs-Package",
        branch: None,
        role: RepoRole::Dll,
        game: None,
        package_dir: None,
        dirs: Some(&[
            "directx11",
            "d3dcompiler",
            "injector",
            "injectorlib",
            "docs",
        ]),
    },
    TrackedRepo {
        alias: "zzmi",
        owner: "leotorrez",
        name: "ZZMI-Package",
        branch: None,
        role: RepoRole::Package,
        game: Some("zzmi"),
        package_dir: Some("ZZMI"),
        dirs: None,
    },
    TrackedRepo {
        alias: "xxmitools",
        owner: "leotorrez",
        name: "XXMITools",
        branch: None,
        role: RepoRole::Tools,
        game: None,
        package_dir: None,
        dirs: None,
    },
    TrackedRepo {
        alias: "migoto",
        owner: "bo3b",
        name: "3Dmigoto",
        branch: None,
        role: RepoRole::Baseline,
        game: None,
        package_dir: None,
        dirs: Some(&["directx11", "d3dcompiler", "injector"]),
    },
    TrackedRepo {
        alias: "dll-fork",
        owner: "Satan1c",
        name: "XXMI-Libs-Package",
        branch: Some("refactor/dev"),
        role: RepoRole::DllFork,
        game: None,
        package_dir: None,
        dirs: Some(&[
            "common",
            "core",
            "docs",
            "graphics",
            "injector",
            "injectorlib",
            "platform",
            "script",
        ]),
    },
];

/// Finds a tracked repo by `owner/name` or alias, case-insensitively.
pub fn find_repo(query: &str) -> Option<&'static TrackedRepo> {
    let lower = query.trim().to_lowercase();
    TRACKED_REPOS
        .iter()
        .find(|r| r.alias == lower || r.full_name().to_lowercase() == lower)
}

pub fn game_repo(game: &str) -> Option<&'static TrackedRepo> {
    let lower = game.trim().to_lowercase();
    TRACKED_REPOS
        .iter()
        .find(|r| r.role == RepoRole::Package && r.game == Some(lower.as_str()))
}

pub fn dll_repo() -> &'static TrackedRepo {
    &TRACKED_REPOS[0]
}

/// A full lowercase git commit id.
pub fn is_sha(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn baseline_repo() -> &'static TrackedRepo {
    &TRACKED_REPOS[3]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn finds_by_alias_and_full_name() {
        assert_eq!(find_repo(" ZZMI ").unwrap().alias, "zzmi");
        assert_eq!(
            find_repo("spectrumqt/xxmi-libs-package").unwrap().alias,
            "dll"
        );
        assert!(find_repo("nope/nope").is_none());
    }

    #[test]
    fn same_named_repos_resolve_apart() {
        let fork = find_repo("satan1c/xxmi-libs-package").unwrap();

        assert_eq!(fork, find_repo("dll-fork").unwrap());
        assert_eq!(fork.name, dll_repo().name);
        assert_ne!(fork.dir_name(), dll_repo().dir_name());
        assert_eq!(find_repo("dll").unwrap().owner, "SpectrumQT");
        assert_eq!(dll_repo().branch, None);
    }

    /// State is keyed by alias; checkouts and git caches by owner and name.
    #[test]
    fn storage_keys_are_unique() {
        let aliases: HashSet<&str> = TRACKED_REPOS.iter().map(|r| r.alias).collect();
        let names: HashSet<String> = TRACKED_REPOS.iter().map(TrackedRepo::full_name).collect();

        assert_eq!(aliases.len(), TRACKED_REPOS.len());
        assert_eq!(names.len(), TRACKED_REPOS.len());
    }

    #[test]
    fn games_map_to_package_repos() {
        assert_eq!(game_repo("ZZMI").unwrap().package_dir, Some("ZZMI"));
        assert!(game_repo("gimi").is_none());
    }
}
