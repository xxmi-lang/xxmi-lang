//! A mod for another game must not take the library away from the mod being edited.

mod common;

use std::path::{Path, PathBuf};

use common::{Client, TempDir, at, uri};
use serde_json::{Value, json};

const SLOT_FIX: &str = "[Present]\nrun = CommandList\\SlotFix\\CleanUp\n";
const WWMI: &str = "[Present]\nrun = CommandList\\WWMIv1\\Initialize\n";
/// Known only to the ZZMI library, and accepted without one while no game is known.
const ZZMI_GLOBAL: &str = "[Present]\nrun = CommandListSkinTexture\n";

const CALL_SHARED: &str = "run = CommandList\\Shared\\List\n";
const SHARED: &str = "namespace = Shared\n[CommandListList]\n";

const CREATED: u32 = 1;

fn no_codes() -> Vec<String> {
    Vec::new()
}

#[test]
fn slot_fix_survives_a_wwmi_mod_unpacked_next_to_it() {
    let dir = TempDir::new("unpacked");
    let zzz = dir.write("zzz/mod.ini", SLOT_FIX);
    let mut client = Client::start();
    client.initialize(&[&dir.0]);
    client.open(&zzz);
    assert_eq!(client.codes(&zzz), no_codes());

    let wuwa = dir.write("wuwa/mod.ini", WWMI);
    client.watched(&[(&wuwa, CREATED)]);
    client.open(&wuwa);

    assert_eq!(client.codes(&zzz), no_codes());
    assert_eq!(client.codes(&wuwa), no_codes());
}

#[test]
fn slot_fix_survives_a_wwmi_mod_opened_from_elsewhere() {
    let dir = TempDir::new("opened");
    let zzz = dir.write("mods/mod.ini", SLOT_FIX);
    let wuwa = dir.write("elsewhere/mod.ini", WWMI);
    let mut client = Client::start();
    client.initialize(&[&dir.0.join("mods")]);
    client.open(&zzz);
    client.open(&wuwa);

    assert_eq!(client.codes(&zzz), no_codes());
    assert_eq!(client.codes(&wuwa), no_codes());

    client.close(&wuwa);
    assert_eq!(client.codes(&zzz), no_codes());
}

#[test]
fn a_file_closed_outside_the_workspace_stops_defining_names() {
    let dir = TempDir::new("closed");
    let user = dir.write("mods/mod.ini", &format!("{SLOT_FIX}{CALL_SHARED}"));
    let shared = format!("namespace = Shared\n{SLOT_FIX}[CommandListList]\n");
    let outside = dir.write("elsewhere/shared.ini", &shared);
    let mut client = Client::start();
    client.initialize(&[&dir.0.join("mods")]);
    client.open(&user);
    assert!(client.codes(&user).contains(&"XM206".to_string()));

    client.open(&outside);
    assert!(!client.codes(&user).contains(&"XM206".to_string()));

    client.close(&outside);
    assert!(client.codes(&user).contains(&"XM206".to_string()));
}

#[test]
fn a_folder_with_both_games_is_still_ambiguous() {
    let dir = TempDir::new("both");
    let plain = dir.write("mod/plain.ini", ZZMI_GLOBAL);
    dir.write("mod/wuwa.ini", WWMI);
    let mut client = Client::start();
    client.initialize(&[&dir.0]);
    client.open(&plain);
    assert_eq!(client.codes(&plain), ["XM201"]);

    let zzz = dir.write("mod/zzz.ini", SLOT_FIX);
    client.watched(&[(&zzz, CREATED)]);

    assert_eq!(client.codes(&plain), no_codes());
}

#[test]
fn a_library_in_another_workspace_folder_joins_the_only_game() {
    let dir = TempDir::new("multi-root");
    let user = dir.write("mods/mod.ini", &format!("{SLOT_FIX}{CALL_SHARED}"));
    let library = dir.write("shared/lib.ini", SHARED);
    let mut client = Client::start();
    client.initialize(&[&dir.0.join("mods"), &dir.0.join("shared")]);
    client.open(&user);
    client.open(&library);

    assert_eq!(client.codes(&user), no_codes());
    assert_eq!(client.codes(&library), no_codes());
}

#[test]
fn a_library_opened_from_elsewhere_joins_the_only_game() {
    let dir = TempDir::new("library-tab");
    let user = dir.write("mods/mod.ini", &format!("{SLOT_FIX}{CALL_SHARED}"));
    let library = dir.write("elsewhere/lib.ini", SHARED);
    let mut client = Client::start();
    client.initialize(&[&dir.0.join("mods")]);
    client.open(&user);
    assert_eq!(client.codes(&user), ["XM206"]);

    client.open(&library);
    assert_eq!(client.codes(&user), no_codes());
}

/// Two mods for different games next to a library that calls them and that both call.
struct Flat {
    _dir: TempDir,
    client: Client,
    zzz: PathBuf,
    wuwa: PathBuf,
    library: PathBuf,
}

impl Flat {
    fn new(name: &str, namespaces: [&str; 2]) -> Self {
        let dir = TempDir::new(name);
        let char_mod = |namespace: &str, body: &str| {
            let call_own = call_draw(namespace);
            format!("namespace = {namespace}\n{body}{CALL_SHARED}{call_own}[CommandListDraw]\n")
        };
        let zzz = dir.write("CharA/mod.ini", &char_mod(namespaces[0], SLOT_FIX));
        let wuwa = dir.write("CharB/mod.ini", &char_mod(namespaces[1], WWMI));
        let calls = namespaces.map(call_draw);
        let library = dir.write("Shared/lib.ini", &format!("{SHARED}{}", calls.concat()));

        let mut client = Client::start();
        client.initialize(&[&dir.0]);
        for path in [&zzz, &wuwa, &library] {
            client.open(path);
        }
        Self {
            _dir: dir,
            client,
            zzz,
            wuwa,
            library,
        }
    }

    fn rename(&mut self, path: &Path, line: u32, character: u32, name: &str) -> Value {
        let mut params = at(&uri(path), line, character);
        params["newName"] = json!(name);
        self.client.request("textDocument/rename", params)
    }

    /// The files that renaming what is at `line` of `path` edits, with the number of edits.
    fn renamed(&mut self, path: &Path, line: u32, character: u32) -> Vec<(String, usize)> {
        edited_files(&self.rename(path, line, character, "Renamed"))
    }
}

fn call_draw(namespace: &str) -> String {
    format!("run = CommandList\\{namespace}\\Draw\n")
}

fn edited_files(edit: &Value) -> Vec<(String, usize)> {
    let changes = edit["changes"].as_object().unwrap().iter();
    let mut files: Vec<_> = changes
        .map(|(uri, edits)| (uri.clone(), edits.as_array().unwrap().len()))
        .collect();
    files.sort();
    files
}

#[test]
fn a_library_between_two_games_is_clean_in_both_directions() {
    let mut flat = Flat::new("flat", ["CharA", "CharB"]);

    for path in [&flat.zzz, &flat.wuwa, &flat.library] {
        assert_eq!(flat.client.codes(path), no_codes(), "{}", path.display());
    }
}

#[test]
fn renaming_in_the_library_reaches_every_game() {
    let mut flat = Flat::new("rename", ["CharA", "CharB"]);
    let library = flat.library.clone();

    let expected = [
        (uri(&flat.zzz), 1),
        (uri(&flat.wuwa), 1),
        (uri(&library), 1),
    ];
    assert_eq!(flat.renamed(&library, 1, 14), expected);
    // The same symbol, by its reference in a mod.
    let zzz = flat.zzz.clone();
    assert_eq!(flat.renamed(&zzz, 3, 25), expected);
}

/// Both mods declare the same name, so either could be what the library's calls mean.
#[test]
fn renaming_in_a_mod_leaves_the_other_game_alone() {
    let mut flat = Flat::new("rename-mod", ["Char", "Char"]);

    for path in [flat.zzz.clone(), flat.wuwa.clone()] {
        let expected = [(uri(&path), 2), (uri(&flat.library), 2)];
        assert_eq!(flat.renamed(&path, 5, 14), expected);
    }
}

/// The name is taken in a file that only the library sees.
#[test]
fn renaming_in_a_mod_respects_the_names_the_library_sees() {
    let mut flat = Flat::new("rename-taken", ["CharA", "Shared"]);
    let zzz = flat.zzz.clone();

    assert_eq!(flat.rename(&zzz, 3, 25, "Draw"), Value::Null);
    assert_ne!(flat.rename(&zzz, 3, 25, "Free"), Value::Null);
}

#[test]
fn navigation_and_completion_cross_between_a_game_and_the_library() {
    let mut flat = Flat::new("navigate", ["CharA", "CharB"]);
    let (zzz, library) = (uri(&flat.zzz), uri(&flat.library));

    let found = flat
        .client
        .request("textDocument/definition", at(&zzz, 3, 25));
    assert!(found.to_string().contains(&library), "{found}");

    let mut params = at(&library, 1, 14);
    params["context"] = json!({ "includeDeclaration": false });
    let found = flat.client.request("textDocument/references", params);
    assert_eq!(found.as_array().unwrap().len(), 2, "{found}");

    for (uri, line, name) in [
        (&zzz, 3, "CommandList\\\\Shared\\\\List"),
        (&library, 2, "CommandList\\\\CharA\\\\Draw"),
        (&library, 3, "CommandList\\\\CharB\\\\Draw"),
    ] {
        let offered = flat
            .client
            .request("textDocument/completion", at(uri, line, 6));
        assert!(offered.to_string().contains(name), "{name}: {offered}");
    }
}
