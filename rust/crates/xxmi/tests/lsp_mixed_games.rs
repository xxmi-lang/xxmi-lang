//! A mod for another game must not take the library away from the mod being edited.

mod common;

use common::{Client, TempDir};

const SLOT_FIX: &str = "[Present]\nrun = CommandList\\SlotFix\\CleanUp\n";
const WWMI: &str = "[Present]\nrun = CommandList\\WWMIv1\\Initialize\n";
/// Known only to the ZZMI library, and accepted without one while no game is known.
const ZZMI_GLOBAL: &str = "[Present]\nrun = CommandListSkinTexture\n";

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
    let call = "[Present]\nrun = CommandList\\Shared\\List\n";
    let user = dir.write("mods/mod.ini", &format!("{SLOT_FIX}{call}"));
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
