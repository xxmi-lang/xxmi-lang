//! Files and folders that go away and come back are picked up again without a restart.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Client, TempDir};

const CREATED: u32 = 1;
const CHANGED: u32 = 2;
const DELETED: u32 = 3;

const CALL: &str = "[Present]\nrun = CommandList\\Lib\\List\n";
const LIBRARY: &str = "namespace = Lib\n[CommandListList]\n";
const D3DX: &str = "[Include]\ninclude = Core\\Lib\\lib.ini\n";

/// A session that has indexed `root`, so the test may change the files on disk.
fn client(root: &Path, open: &Path) -> Client {
    let mut client = Client::start();
    client.initialize(&[root]);
    client.open(open);
    client.codes(open);
    client
}

/// The library is resolved when nothing about it is reported.
fn is_defined(client: &mut Client, user: &Path) -> bool {
    !client.codes(user).contains(&"XM206".to_string())
}

fn move_to(dir: &TempDir, folder: &Path, name: &str) -> PathBuf {
    let target = dir.0.join(name);
    fs::rename(folder, &target).unwrap();
    target
}

#[test]
fn a_folder_moved_away_and_back_is_indexed_again() {
    let dir = TempDir::new("back");
    let user = dir.write("mods/user/mod.ini", CALL);
    dir.write("mods/lib/deep/lib.ini", LIBRARY);
    let root = dir.0.join("mods");
    let library = root.join("lib");
    let mut client = client(&root, &user);
    assert!(is_defined(&mut client, &user));

    let away = move_to(&dir, &library, "away");
    client.watched(&[(&library, DELETED)]);
    assert!(!is_defined(&mut client, &user));

    fs::rename(&away, &library).unwrap();
    client.watched(&[(&library, CREATED)]);
    assert!(is_defined(&mut client, &user));
}

#[test]
fn a_package_library_outside_the_workspace_comes_back() {
    let dir = TempDir::new("package");
    dir.write("pkg/d3dx.ini", D3DX);
    dir.write("pkg/Core/Lib/lib.ini", LIBRARY);
    let user = dir.write("pkg/Mods/mod.ini", CALL);
    let library = dir.0.join("pkg/Core/Lib");
    let mut client = client(&dir.0.join("pkg/Mods"), &user);
    assert!(is_defined(&mut client, &user));

    let away = move_to(&dir, &library, "away");
    client.watched(&[(&library, DELETED)]);
    assert!(!is_defined(&mut client, &user));

    fs::rename(&away, &library).unwrap();
    client.watched(&[(&library, CREATED)]);
    assert!(is_defined(&mut client, &user));
}

#[test]
fn a_whole_package_outside_the_workspace_comes_back() {
    let dir = TempDir::new("core");
    let main = dir.write("pkg/d3dx.ini", D3DX);
    let library = dir.write("pkg/Core/Lib/lib.ini", LIBRARY);
    let user = dir.write("pkg/Mods/mod.ini", CALL);
    let mut client = client(&dir.0.join("pkg/Mods"), &user);

    fs::remove_file(&main).unwrap();
    fs::remove_file(&library).unwrap();
    client.watched(&[(&main, DELETED), (&library, DELETED)]);
    assert!(!is_defined(&mut client, &user));

    dir.write("pkg/d3dx.ini", D3DX);
    dir.write("pkg/Core/Lib/lib.ini", LIBRARY);
    client.watched(&[(&main, CREATED)]);
    assert!(is_defined(&mut client, &user));
}

#[test]
fn a_folder_replaced_within_one_batch_is_read_again() {
    let dir = TempDir::new("replaced");
    let user = dir.write("mods/user/mod.ini", CALL);
    let old = dir.write("mods/lib/old.ini", "namespace = Other\n");
    let library = dir.0.join("mods/lib");
    let mut client = client(&dir.0.join("mods"), &user);
    assert!(!is_defined(&mut client, &user));

    fs::remove_file(&old).unwrap();
    dir.write("mods/lib/new.ini", LIBRARY);
    client.watched(&[(&library, DELETED), (&library, CREATED)]);
    assert!(is_defined(&mut client, &user));
}

#[test]
fn nested_folders_created_in_one_batch_are_all_indexed() {
    let dir = TempDir::new("nested");
    let user = dir.write("mods/user/mod.ini", CALL);
    let mut client = client(&dir.0.join("mods"), &user);

    dir.write("mods/lib/deep/er/lib.ini", LIBRARY);
    let folders = ["mods/lib/deep/er", "mods/lib/deep", "mods/lib"].map(|name| dir.0.join(name));
    client.watched(&[
        (&folders[0], CREATED),
        (&folders[1], CREATED),
        (&folders[2], CREATED),
    ]);
    assert!(is_defined(&mut client, &user));
}

/// The outer folder is in no workspace folder, so scanning it loads nothing.
#[test]
fn a_workspace_folder_created_with_the_one_around_it_is_indexed() {
    let dir = TempDir::new("around");
    let user = dir.write("user/mod.ini", CALL);
    let mods = dir.0.join("pack/mods");
    let mut client = Client::start();
    client.initialize(&[&dir.0.join("user"), &mods]);
    client.open(&user);
    assert!(!is_defined(&mut client, &user));

    dir.write("pack/mods/lib.ini", LIBRARY);
    client.watched(&[(&dir.0.join("pack"), CREATED), (&mods, CREATED)]);
    assert!(is_defined(&mut client, &user));
}

#[test]
fn a_file_that_came_back_as_changed_is_indexed_again() {
    let dir = TempDir::new("changed");
    let user = dir.write("mods/user/mod.ini", CALL);
    let library = dir.write("mods/lib/lib.ini", LIBRARY);
    let mut client = client(&dir.0.join("mods"), &user);

    fs::remove_file(&library).unwrap();
    client.watched(&[(&library, CHANGED)]);
    assert!(!is_defined(&mut client, &user));

    dir.write("mods/lib/lib.ini", LIBRARY);
    client.watched(&[(&library, CHANGED)]);
    assert!(is_defined(&mut client, &user));
}

#[test]
fn a_created_folder_obeys_the_exclusions_of_the_startup_index() {
    let dir = TempDir::new("excluded");
    let user = dir.write("mods/user/mod.ini", CALL);
    let mut client = client(&dir.0.join("mods"), &user);

    for folder in ["DISABLED lib", ".hidden", "node_modules"] {
        dir.write(&format!("mods/{folder}/lib.ini"), LIBRARY);
        client.watched(&[(&dir.0.join("mods").join(folder), CREATED)]);
        assert!(!is_defined(&mut client, &user), "{folder}");
    }

    dir.write("outside/lib.ini", LIBRARY);
    client.watched(&[(&dir.0.join("outside"), CREATED)]);
    assert!(!is_defined(&mut client, &user));
}

/// Permissions can't make a file unreadable on Windows, or for root.
#[cfg(unix)]
#[test]
fn an_unreadable_library_keeps_its_names_until_it_is_deleted() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("unreadable");
    let user = dir.write("mods/user/mod.ini", CALL);
    let library = dir.write("mods/lib/lib.ini", LIBRARY);
    let mut client = client(&dir.0.join("mods"), &user);

    fs::set_permissions(&library, fs::Permissions::from_mode(0o000)).unwrap();
    client.watched(&[(&library, CHANGED)]);
    assert!(is_defined(&mut client, &user));

    fs::remove_file(&library).unwrap();
    client.watched(&[(&library, DELETED)]);
    assert!(!is_defined(&mut client, &user));
}
