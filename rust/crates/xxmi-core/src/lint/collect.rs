//! `.ini` files under a path, in a stable order.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::paths::resolve_path;

/// `.ini` files under `path` (a file is returned as is), in a stable order.
pub fn collect_ini_files(path: &Path) -> io::Result<Vec<PathBuf>> {
    let full = resolve_path(path);
    if !fs::metadata(&full)?.is_dir() {
        return Ok(vec![full]);
    }

    let mut out = Vec::new();
    walk(&full, &mut out)?;
    Ok(out)
}

/// The files of `collect_ini_files(root)` that are `path` or lie below it.
/// Like the walk from `root`, this doesn't enter a symlinked folder.
pub fn collect_below(root: &Path, path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    if fs::symlink_metadata(path)?.is_dir() {
        if is_walked(root, path) {
            walk(path, &mut out)?;
        }
    } else if is_collected(root, path) && fs::metadata(path)?.is_file() {
        out.push(path.to_path_buf());
    }
    Ok(out)
}

/// Whether `collect_ini_files(root)` returns `path`:
/// a `.ini` file under the resolved `root` with no skipped name on the way.
pub fn is_collected(root: &Path, path: &Path) -> bool {
    let named_ini = path
        .file_name()
        .is_some_and(|name| is_ini(&name.to_string_lossy()));
    named_ini && path != root && is_walked(root, path)
}

/// Whether `path` is `root`, or below it with no skipped name on the way.
fn is_walked(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|relative| {
        !relative
            .components()
            .any(|c| is_skipped(&c.as_os_str().to_string_lossy()))
    })
}

fn is_skipped(name: &str) -> bool {
    name.starts_with('.') || name == "node_modules"
}

fn is_ini(name: &str) -> bool {
    name.to_lowercase().ends_with(".ini")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries: Vec<(String, fs::FileType)> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        entries.push((
            entry.file_name().to_string_lossy().into_owned(),
            entry.file_type()?,
        ));
    }
    // JavaScript compares names by UTF-16 code unit.
    entries.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));

    for (name, file_type) in entries {
        if is_skipped(&name) {
            continue;
        }

        let child = dir.join(&name);
        if file_type.is_dir() {
            walk(&child, out)?;
        } else if is_ini(&name) {
            out.push(child);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_ini_files_without_hidden_or_vendored_folders() {
        let root = Path::new("/mods");
        let collected = |path: &str| is_collected(root, Path::new(path));

        assert!(collected("/mods/a/b.INI"));
        assert!(!collected("/mods/a/b.txt"));
        assert!(!collected("/mods/.git/b.ini"));
        assert!(!collected("/mods/node_modules/x/b.ini"));
        assert!(!collected("/mods/a/.hidden.ini"));
        assert!(!collected("/other/b.ini"));
        assert!(!collected("/mods"));
        assert!(!is_collected(
            Path::new("/pack.ini"),
            Path::new("/pack.ini")
        ));
    }
}
