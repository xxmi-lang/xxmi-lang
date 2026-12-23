//! The workspace folders, and which of them are too broad to scan.

use std::fs;
use std::path::{Path, PathBuf};

use xxmi_core::paths::{is_below, relative_path};

pub struct Roots {
    folders: Vec<PathBuf>,
    /// Never scanned: a whole drive or home directory takes ages and is mostly not mods.
    broad: Vec<PathBuf>,
}

impl Roots {
    pub fn new(roots: Vec<PathBuf>, home: Option<&Path>) -> Self {
        let home = home.map(real_path);
        let (broad, folders) = roots
            .into_iter()
            .partition(|root| is_broad(&real_path(root), home.as_deref()));
        Self { folders, broad }
    }

    /// The folders to index.
    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }

    pub fn broad(&self) -> &[PathBuf] {
        &self.broad
    }

    /// The nearest indexed folder above a path.
    pub fn nearest(&self, path: &Path) -> Option<&Path> {
        self.folders
            .iter()
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.as_os_str().len())
            .map(PathBuf::as_path)
    }

    /// Whether a path is in the workspace only because of a folder too broad to index.
    pub fn is_only_in_broad(&self, path: &Path) -> bool {
        self.nearest(path).is_none() && self.broad.iter().any(|root| path.starts_with(root))
    }
}

/// The file system root (also of a Windows drive or share), the home directory or one above it.
/// An external drive mounted in a folder is not broad: it may hold nothing but mods.
fn is_broad(root: &Path, home: Option<&Path>) -> bool {
    root.parent().is_none() || home.is_some_and(|home| is_same_or_below(home, root))
}

/// Not `Path::starts_with`, which takes `\\?\C:\` and `C:\` for different drives on Windows:
/// `real_path` adds that prefix only to paths it can resolve.
fn is_same_or_below(path: &Path, folder: &Path) -> bool {
    relative_path(folder, path).is_empty() || is_below(path, folder)
}

/// A path that can't be resolved is compared as it is.
fn real_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE_SYSTEM_ROOT: &str = if cfg!(windows) { r"C:\" } else { "/" };

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        let root = Path::new(FILE_SYSTEM_ROOT);
        names.iter().map(|name| root.join(name)).collect()
    }

    #[test]
    fn the_file_system_root_and_home_are_broad_but_not_the_folders_in_them() {
        let all = paths(&["", "no-such-home", "no-such-home/mods"]);
        let roots = Roots::new(all.clone(), Some(&all[1]));

        assert_eq!(roots.broad(), &all[..2]);
        assert_eq!(roots.folders(), &all[2..]);
    }

    #[test]
    fn folders_above_home_are_broad_but_not_the_ones_beside_it() {
        let all = paths(&["Users", "Users/me", "Users/me2", "Users/m", "Volumes/X"]);
        let roots = Roots::new(all.clone(), Some(&all[1]));

        assert_eq!(roots.broad(), &all[..2]);
        assert_eq!(roots.folders(), &all[2..]);
    }

    #[cfg(windows)]
    #[test]
    fn home_is_recognised_however_windows_spells_it() {
        let broad = [
            r"C:\",
            r"\\?\C:\",
            r"D:\",
            r"C:\Users",
            r"c:\Users",
            r"\\?\C:\Users",
            r"C:\Users/me",
            r"c:\users\ME",
            r"\\?\C:\Users\me",
        ];
        let narrow = [
            r"D:\Users",
            r"C:\Users\me2",
            r"\\?\C:\Users\m",
            r"C:\Users\me\mods",
            r"c:\Users/me/mods",
        ];

        for home in [r"C:\Users\me", r"c:\Users/me", r"\\?\C:\Users\me"] {
            let is_broad = |root: &str| is_broad(Path::new(root), Some(Path::new(home)));
            for root in broad {
                assert!(is_broad(root), "{root} with home {home}");
            }
            for root in narrow {
                assert!(!is_broad(root), "{root} with home {home}");
            }
        }
    }

    #[test]
    fn the_nearest_folder_is_matched_by_whole_names() {
        let all = paths(&["v/mods", "v/mods/a", "v/mods2/x.ini", "v/mods/a/x.ini"]);
        let roots = Roots::new(all[..2].to_vec(), None);

        assert_eq!(roots.nearest(&all[2]), None);
        assert_eq!(roots.nearest(&all[3]), Some(all[1].as_path()));
    }

    #[test]
    fn a_nested_folder_is_not_only_in_the_broad_one() {
        let all = paths(&["", "mods", "mods/x.ini", "other/x.ini"]);
        let roots = Roots::new(all[..2].to_vec(), None);

        assert!(!roots.is_only_in_broad(&all[2]));
        assert!(roots.is_only_in_broad(&all[3]));
    }

    #[cfg(unix)]
    #[test]
    fn home_is_recognised_through_a_symlink() {
        let dir = std::env::temp_dir().join(format!("xxmi-roots-{}", std::process::id()));
        let (home, link) = (dir.join("home"), dir.join("link"));
        fs::create_dir_all(&home).unwrap();
        std::os::unix::fs::symlink(&home, &link).unwrap();

        let roots = Roots::new(vec![link.clone()], Some(&home));
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(roots.broad(), [link]);
    }
}
