//! XM107 only compares files the DLL loads: not disabled ones, and not ones that are gone.
//! `paths_under` is how the server finds the stale entries of a deleted folder.

use std::fs;
use std::path::{Path, PathBuf};

use xxmi_core::lint::{ConfigLoader, LintOptions, lint_file};
use xxmi_core::paths::resolve_path;
use xxmi_core::workspace::Workspace;

const D3DX: &str = "[Include]\ninclude_recursive = Mods\nexclude_recursive = DISABLED*\n";
const SHARED: &str = "namespace = Shared\n[ResourceBlendCopy]\n";

/// A scratch folder that is removed with it.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("xxmi-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(resolve_path(&path))
    }

    fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn workspace(files: &[&Path], root: &Path) -> Workspace {
    let options = LintOptions::bundled();
    let mut workspace = Workspace::new(options.lookup, &options.snapshots);
    for file in files {
        workspace.add_target(file, root).unwrap();
    }
    workspace
}

fn duplicates(workspace: &Workspace, path: &Path) -> usize {
    let options = LintOptions {
        rules: Some(vec!["XM107".to_string()]),
        ..LintOptions::bundled()
    };
    let id = workspace.file_id(&resolve_path(path)).unwrap();
    lint_file(id, workspace, &options, &ConfigLoader::default())
        .unwrap()
        .len()
}

#[test]
fn a_file_that_is_gone_no_longer_clashes() {
    let dir = Dir::new("gone");
    let kept = dir.write("Zed/kept.ini", SHARED);
    let doomed = dir.write("Dev/doomed.ini", SHARED);
    let workspace = workspace(&[&kept, &doomed], &dir.0);
    assert_eq!(duplicates(&workspace, &kept), 1);

    fs::remove_dir_all(dir.0.join("Dev")).unwrap();

    assert_eq!(duplicates(&workspace, &kept), 0);
}

#[test]
fn disabled_folders_and_files_never_clash() {
    let dir = Dir::new("disabled");
    dir.write("d3dx.ini", D3DX);
    let kept = dir.write("Mods/Zed/kept.ini", SHARED);
    let hidden = [
        dir.write("Mods/Dev/DISABLED/deep/a.ini", SHARED),
        dir.write("Mods/Dev/disabled_old/a.ini", SHARED),
        dir.write("Mods/Dev/DisabledCopy.ini", SHARED),
    ];
    let mut files = vec![kept.as_path()];
    files.extend(hidden.iter().map(PathBuf::as_path));
    let workspace = workspace(&files, &dir.0);

    assert_eq!(duplicates(&workspace, &kept), 0);
}

#[test]
fn disabled_folders_never_clash_outside_a_package() {
    let dir = Dir::new("loose");
    let kept = dir.write("Zed/kept.ini", SHARED);
    let hidden = dir.write("Dev/DISABLED/a.ini", SHARED);
    let workspace = workspace(&[&kept, &hidden], &dir.0);

    assert_eq!(duplicates(&workspace, &kept), 0);
    assert_eq!(duplicates(&workspace, &hidden), 0);
}

#[test]
fn paths_under_a_folder_are_its_nested_files_only() {
    let dir = Dir::new("under");
    let direct = dir.write("Dev/a.ini", SHARED);
    let nested = dir.write("Dev/deep/er/b.ini", SHARED);
    let sibling = dir.write("DevTools/c.ini", SHARED);
    let other = dir.write("Zed/d.ini", SHARED);
    let workspace = workspace(&[&direct, &nested, &sibling, &other], &dir.0);

    let mut found = workspace.paths_under(&dir.0.join("Dev"));
    found.sort();

    assert_eq!(found, [direct, nested]);
    assert!(workspace.paths_under(&dir.0.join("Dev/a.ini")).is_empty());
}

#[test]
fn paths_under_follows_the_platform_case_rules() {
    let dir = Dir::new("under-case");
    let file = dir.write("Dev/a.ini", SHARED);
    let workspace = workspace(&[&file], &dir.0);

    let found = workspace.paths_under(&dir.0.join("dEV"));

    assert_eq!(!found.is_empty(), cfg!(windows));
}
