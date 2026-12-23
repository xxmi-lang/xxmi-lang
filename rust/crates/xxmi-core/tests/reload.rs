//! A read that fails for a moment must not cost the workspace a file; a deletion must.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::Dir;
use xxmi_core::lint::LintOptions;
use xxmi_core::workspace::Workspace;

const LIBRARY: &str = "namespace = Lib\n[CommandListShared]\n";

/// A folder holding one loaded library.
struct Fixture {
    dir: Dir,
    library: PathBuf,
    workspace: Workspace,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = Dir::new(name);
        let library = dir.write("library.ini", LIBRARY);

        let options = LintOptions::bundled();
        let mut workspace = Workspace::new(options.lookup, &options.snapshots);
        workspace.add_target(&library, &dir.0).unwrap();
        Self {
            dir,
            library,
            workspace,
        }
    }

    fn sections(&self) -> usize {
        let files = self.workspace.files();
        files.iter().map(|file| file.sections.len()).sum()
    }
}

/// Runs `during` while `path` exists but can't be read.
#[cfg(unix)]
fn while_unreadable<T>(path: &Path, during: impl FnOnce() -> T) -> T {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    let result = during();
    fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
    result
}

#[cfg(windows)]
fn while_unreadable<T>(path: &Path, during: impl FnOnce() -> T) -> T {
    use std::os::windows::fs::OpenOptionsExt;

    let _exclusive = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap();
    during()
}

/// False for the superuser, who reads a file whatever its mode is.
fn is_unreadable(path: &Path) -> bool {
    fs::read(path).is_err()
}

#[test]
fn an_unreadable_file_keeps_its_last_content() {
    let mut fixture = Fixture::new("unreadable");
    let library = fixture.library.clone();

    while_unreadable(&library, || {
        let reloaded = fixture.workspace.reload(&library);
        assert_eq!(reloaded.is_err(), is_unreadable(&library));
    });
    assert_eq!(fixture.sections(), 1);

    fs::write(&library, format!("{LIBRARY}[CommandListMore]\n")).unwrap();
    assert!(fixture.workspace.reload(&library).unwrap().is_some());
    assert_eq!(fixture.sections(), 2);
}

#[test]
fn closing_a_buffer_over_an_unreadable_file_keeps_the_buffer_content() {
    let mut fixture = Fixture::new("close");
    let library = fixture.library.clone();
    let edited = format!("{LIBRARY}[CommandListMore]\n");
    fixture
        .workspace
        .open_document(&library, edited, &fixture.dir.0)
        .unwrap();

    while_unreadable(&library, || {
        let closed = fixture.workspace.close_document(&library);
        assert_eq!(closed.is_err(), is_unreadable(&library));
        assert_eq!(fixture.sections(), if closed.is_err() { 2 } else { 1 });
    });
}

#[test]
fn a_deleted_file_is_removed() {
    let mut fixture = Fixture::new("deleted");
    let library = fixture.library.clone();
    fs::remove_file(&library).unwrap();

    assert!(fixture.workspace.reload(&library).unwrap().is_none());
    assert!(fixture.workspace.files().is_empty());
}

#[test]
fn a_file_whose_folder_became_a_file_is_removed() {
    let mut fixture = Fixture::new("folder");
    let library = fixture.library.clone();
    fs::remove_dir_all(&fixture.dir.0).unwrap();
    fs::write(&fixture.dir.0, "").unwrap();

    let reloaded = fixture.workspace.reload(&library);
    fs::remove_file(&fixture.dir.0).unwrap();

    assert!(reloaded.unwrap().is_none());
}

#[test]
fn a_file_is_reloaded_only_when_its_text_changed() {
    let mut fixture = Fixture::new("same");
    let library = fixture.library.clone();
    let other = fixture.dir.write("other.ini", "");
    fixture
        .workspace
        .add_target(&other, &fixture.dir.0)
        .unwrap();

    // A reload would move the file to the end of the load order.
    let unchanged = fixture.workspace.reload_changed(&library).unwrap();
    assert_eq!(unchanged, Some(0));

    fs::write(&library, format!("{LIBRARY}[CommandListMore]\n")).unwrap();
    let changed = fixture.workspace.reload_changed(&library).unwrap();
    assert_eq!(changed, Some(1));
    assert_eq!(fixture.sections(), 2);
}
