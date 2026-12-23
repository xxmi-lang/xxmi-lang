//! A home directory opened as a workspace folder is not scanned.
//! The tests use a temporary one; the file system root is only covered by unit tests.

mod common;

use std::fs;
use std::path::Path;

use common::{Client, TempDir, uri};
use serde_json::json;

const CREATED: u32 = 1;
const DELETED: u32 = 3;

const CALL: &str = "[Present]\nrun = CommandList\\Lib\\List\n";
const LIBRARY: &str = "namespace = Lib\n[CommandListList]\n";

fn client(home: &Path, roots: &[&Path]) -> Client {
    let home = home.to_str().unwrap();
    let mut client = Client::start_with_env(&[("HOME", home), ("USERPROFILE", home)]);
    client.initialize(roots);
    client
}

#[test]
fn home_is_not_scanned_but_a_folder_nested_in_it_is() {
    let home = TempDir::new("home");
    home.write("stray/stray.ini", "namespace = Stray\n[CommandListList]\n");
    home.write("mods/lib/lib.ini", LIBRARY);
    let user = home.write("mods/user/lib.ini", CALL);
    let stray = home.write(
        "mods/user/stray.ini",
        "[Present]\nrun = CommandList\\Stray\\List\n",
    );
    let mut client = client(&home.0, &[&home.0, &home.0.join("mods")]);
    client.open(&user);
    client.open(&stray);

    assert_eq!(client.codes(&user), Vec::<String>::new());
    assert_eq!(client.codes(&stray), ["XM206"]);

    let [message] = client.shown.as_slice() else {
        panic!("expected one message: {:?}", client.shown);
    };
    let name = home.0.file_name().unwrap().to_string_lossy();
    assert!(message.contains(&format!("{name}.")), "{message}");
}

#[test]
fn events_from_the_rest_of_home_are_ignored() {
    let home = TempDir::new("home-events");
    let user = home.write("mods/mod.ini", CALL);
    let mut client = client(&home.0, &[&home.0, &home.0.join("mods")]);
    client.open(&user);
    assert_eq!(client.codes(&user), ["XM206"]);

    // The answer to the settings request, sent while reading the first diagnostics, lints again.
    client.codes(&user);
    client.diagnostics.clear();

    let library = home.write("other/lib.ini", LIBRARY);
    client.watched(&[(&library, CREATED), (&home.0.join("other"), CREATED)]);
    let document = json!({ "textDocument": { "uri": uri(&user) } });
    client.request("textDocument/documentSymbol", document);
    assert_eq!(client.diagnostics, [], "nothing is linted again");
}

#[test]
fn a_file_opened_in_home_still_follows_its_own_folder() {
    let home = TempDir::new("home-file");
    let text = format!("[Include]\ninclude = lib\\lib.ini\n{CALL}");
    let user = home.write("mod/mod.ini", &text);
    let library = home.write("mod/lib/lib.ini", LIBRARY);
    let mut client = client(&home.0, &[&home.0]);
    client.open(&user);
    assert_eq!(client.codes(&user), Vec::<String>::new());

    fs::remove_file(&library).unwrap();
    client.watched(&[(&library, DELETED)]);
    assert!(client.codes(&user).contains(&"XM206".to_string()));

    home.write("mod/lib/lib.ini", LIBRARY);
    client.watched(&[(&library, CREATED)]);
    assert_eq!(client.codes(&user), Vec::<String>::new());
}
