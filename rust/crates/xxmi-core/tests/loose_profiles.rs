//! Mods that sit in no package: each is checked against the game its nearest references name.

use std::fs;
use std::path::{Path, PathBuf};

use xxmi_core::lint::{ConfigLoader, LintOptions, lint_paths, lint_texts};
use xxmi_core::paths::{PathResolver, resolve_path};
use xxmi_core::profile;
use xxmi_core::workspace::Workspace;

const SLOT_FIX: &str = "[Present]\nrun = CommandList\\SlotFix\\CleanUp\n";
const WWMI: &str = "[Present]\nrun = CommandList\\WWMIv1\\Initialize\n";
const SHARED: &str = "namespace = Shared\n[CommandListList]\n";

const SLOT_FIX_LIST: &str = "CommandList\\SlotFix\\CleanUp";
const SHARED_LIST: &str = "CommandList\\Shared\\List";

/// Files on no disk, loaded the way the language server indexes a workspace folder.
struct Loose(Workspace);

impl Loose {
    fn new(root: &str, files: &[(&str, &str)]) -> Self {
        let paths = files.iter().map(|(path, _)| Path::new(path));
        let options = LintOptions::bundled();
        let mut loose = Self(Workspace::with_resolver(
            options.lookup,
            &options.snapshots,
            PathResolver::in_memory(paths),
        ));
        for (path, text) in files {
            loose.open(path, text, root);
        }
        loose
    }

    fn open(&mut self, path: &str, text: &str, root: &str) {
        let root = resolve_path(Path::new(root));
        self.0
            .open_document(Path::new(path), text.to_string(), &root)
            .unwrap();
    }

    fn profile(&self, path: &str) -> &'static str {
        self.0.profile_for(&self.0.files()[self.id(path)]).id
    }

    fn defines(&self, path: &str, list: &str) -> bool {
        let symbols = self.0.symbols_for(&self.0.files()[self.id(path)]);
        !symbols.sections_named(list).is_empty()
    }

    fn id(&self, path: &str) -> usize {
        self.0.file_id(&resolve_path(Path::new(path))).unwrap()
    }
}

#[test]
fn mods_of_two_games_side_by_side_keep_their_own_library() {
    let loose = Loose::new("/v", &[("/v/zzz/a.ini", SLOT_FIX), ("/v/wuwa/b.ini", WWMI)]);

    assert_eq!(loose.profile("/v/zzz/a.ini"), "zzmi");
    assert!(loose.defines("/v/zzz/a.ini", SLOT_FIX_LIST));
    assert_eq!(loose.profile("/v/wuwa/b.ini"), "wwmi");
    assert!(!loose.defines("/v/wuwa/b.ini", SLOT_FIX_LIST));
}

#[test]
fn a_mod_opened_from_elsewhere_leaves_the_others_alone() {
    let mut loose = Loose::new("/v", &[("/v/a.ini", SLOT_FIX), ("/v/part.ini", SHARED)]);
    loose.open("/other/b.ini", WWMI, "/other");

    assert_eq!(loose.profile("/v/a.ini"), "zzmi");
    assert_eq!(loose.profile("/v/part.ini"), "zzmi");
    assert_eq!(loose.profile("/other/b.ini"), "wwmi");
}

#[test]
fn a_file_without_references_takes_the_nearest_ones() {
    let loose = Loose::new(
        "/v",
        &[
            ("/v/zzz/parts/deep/a.ini", SLOT_FIX),
            ("/v/zzz/other/plain.ini", SHARED),
            ("/v/wuwa/b.ini", WWMI),
            ("/v/wuwa/plain.ini", "[Constants]\n"),
            ("/v/plain.ini", "[Constants]\n"),
        ],
    );

    assert_eq!(loose.profile("/v/zzz/other/plain.ini"), "zzmi");
    assert!(loose.defines("/v/zzz/parts/deep/a.ini", SHARED_LIST));
    assert_eq!(loose.profile("/v/wuwa/plain.ini"), "wwmi");
    // The nearest level with any reference has both games.
    assert_eq!(loose.profile("/v/plain.ini"), "xxmi");
}

#[test]
fn a_folder_with_both_games_stays_ambiguous_for_its_other_files() {
    let loose = Loose::new(
        "/v",
        &[
            ("/v/mod/a.ini", SLOT_FIX),
            ("/v/mod/b.ini", WWMI),
            ("/v/mod/plain.ini", "[Constants]\n"),
            ("/v/mod/both.ini", &format!("{SLOT_FIX}{WWMI}")),
        ],
    );

    assert_eq!(loose.profile("/v/mod/plain.ini"), "xxmi");
    assert_eq!(loose.profile("/v/mod/both.ini"), "xxmi");
}

#[test]
fn files_of_one_game_share_symbols_across_folders() {
    let loose = Loose::new(
        "/v",
        &[
            ("/v/one/a.ini", SLOT_FIX),
            ("/v/two/b.ini", &format!("{SHARED}{SLOT_FIX}")),
            ("/v/three/c.ini", WWMI),
        ],
    );

    assert!(loose.defines("/v/one/a.ini", SHARED_LIST));
    assert!(!loose.defines("/v/three/c.ini", SHARED_LIST));
}

#[test]
fn the_search_stops_at_the_folder_a_file_was_loaded_from() {
    let mut loose = Loose::new("/v/mods", &[("/v/mods/plain.ini", SHARED)]);
    loose.open("/v/other/a.ini", SLOT_FIX, "/v/other");
    loose.open("/elsewhere/b.ini", WWMI, "/elsewhere");

    assert_eq!(loose.profile("/v/mods/plain.ini"), "xxmi");
}

#[test]
fn a_file_without_evidence_joins_the_only_game() {
    let mut loose = Loose::new("/v/mods", &[("/v/mods/a.ini", SLOT_FIX)]);
    loose.open("/v/shared/lib.ini", SHARED, "/v/shared");

    assert_eq!(loose.profile("/v/shared/lib.ini"), "zzmi");
    assert!(loose.defines("/v/mods/a.ini", SHARED_LIST));
    assert!(loose.defines("/v/shared/lib.ini", SLOT_FIX_LIST));
}

#[test]
fn a_file_for_several_games_keeps_the_others_undecided() {
    let both = format!("{SLOT_FIX}{WWMI}");
    let mut loose = Loose::new("/v/a", &[("/v/a/a.ini", SLOT_FIX)]);
    loose.open("/v/b/both.ini", &both, "/v/b");
    loose.open("/v/shared/lib.ini", SHARED, "/v/shared");

    assert_eq!(loose.profile("/v/shared/lib.ini"), "xxmi");
    assert!(loose.defines("/v/a/a.ini", SHARED_LIST));
}

/// A mod in its own namespace, with a `Draw` list that others can run.
fn char_mod(namespace: &str, body: &str) -> String {
    format!("namespace = {namespace}\n{body}[CommandListDraw]\n")
}

#[test]
fn an_undecided_file_and_every_game_see_each_other() {
    let loose = Loose::new(
        "/v",
        &[
            ("/v/CharA/a.ini", &char_mod("CharA", SLOT_FIX)),
            ("/v/CharB/b.ini", &char_mod("CharB", WWMI)),
            ("/v/Shared/lib.ini", SHARED),
        ],
    );
    let (a, b) = ("CommandList\\CharA\\Draw", "CommandList\\CharB\\Draw");

    assert_eq!(loose.profile("/v/Shared/lib.ini"), "xxmi");
    assert!(loose.defines("/v/CharA/a.ini", SHARED_LIST));
    assert!(loose.defines("/v/CharB/b.ini", SHARED_LIST));
    assert!(loose.defines("/v/Shared/lib.ini", a));
    assert!(loose.defines("/v/Shared/lib.ini", b));

    assert!(!loose.defines("/v/CharA/a.ini", b));
    assert!(!loose.defines("/v/CharB/b.ini", a));
    assert!(!loose.defines("/v/Shared/lib.ini", SLOT_FIX_LIST));
}

#[test]
fn the_setting_wins_for_every_file() {
    let mut loose = Loose::new("/v", &[("/v/a.ini", SLOT_FIX), ("/v/b/b.ini", WWMI)]);
    loose.0.set_profile_override(profile::by_id("gimi"));

    assert_eq!(loose.profile("/v/a.ini"), "gimi");
    assert_eq!(loose.profile("/v/b/b.ini"), "gimi");
}

#[test]
fn files_linted_together_find_each_others_references() {
    let call = format!("{SLOT_FIX}run = CommandList\\Shared\\List\n");
    let files = [
        ("/v/mod/a.ini", call.as_str()),
        ("/v/mod/sub/part.ini", SHARED),
    ];
    let files = files.map(|(path, text)| (PathBuf::from(path), text.to_string()));

    let result = lint_texts(&files, &LintOptions::bundled(), &ConfigLoader::disabled()).unwrap();
    assert_eq!(result.summary.error + result.summary.warning, 0);
}

#[test]
fn calls_between_two_games_and_an_undecided_file_are_clean() {
    let call_shared = "run = CommandList\\Shared\\List\n";
    let call_both = "run = CommandList\\CharA\\Draw\nrun = CommandList\\CharB\\Draw\n";
    let a = char_mod("CharA", &format!("{SLOT_FIX}{call_shared}"));
    let b = char_mod("CharB", &format!("{WWMI}{call_shared}"));
    let files = [
        ("/v/CharA/a.ini", a),
        ("/v/CharB/b.ini", b),
        ("/v/Shared/lib.ini", format!("{SHARED}{call_both}")),
    ];
    let files = files.map(|(path, text)| (PathBuf::from(path), text));

    let result = lint_texts(&files, &LintOptions::bundled(), &ConfigLoader::disabled()).unwrap();
    let found: Vec<_> = result.files.iter().flat_map(|f| &f.diagnostics).collect();
    assert!(found.is_empty(), "{found:?}");
}

/// A folder on disk, removed when the test ends.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("xxmi-loose-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(resolve_path(&dir))
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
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

#[test]
fn single_files_linted_together_find_each_others_references() {
    let dir = Dir::new("lint");
    let call = format!("{SLOT_FIX}run = CommandList\\Shared\\List\n");
    let paths = [dir.write("a.ini", &call), dir.write("sub/part.ini", SHARED)];

    let result = lint_paths(&paths, &LintOptions::bundled()).unwrap();
    assert_eq!(result.summary.error + result.summary.warning, 0);
}

#[test]
fn a_released_file_goes_with_the_files_only_it_includes() {
    let dir = Dir::new("release");
    let options = LintOptions::bundled();
    let mut workspace = Workspace::new(options.lookup, &options.snapshots);

    dir.write("own.ini", "");
    dir.write("common.ini", "");
    let kept = dir.write("kept.ini", "[Include]\ninclude = common.ini\n");
    let released = dir.write(
        "released.ini",
        "[Include]\ninclude = common.ini\ninclude = own.ini\n",
    );
    workspace.add_target(&kept, &dir.0).unwrap();
    workspace.add_target(&released, &dir.0).unwrap();
    assert_eq!(workspace.files().len(), 4);

    workspace.release(&released);

    let mut left: Vec<_> = workspace.files().iter().map(|f| f.path.clone()).collect();
    left.sort();
    assert_eq!(left, [dir.0.join("common.ini"), kept]);
}

#[test]
fn a_released_file_stays_while_another_one_includes_it() {
    let dir = Dir::new("included");
    let options = LintOptions::bundled();
    let mut workspace = Workspace::new(options.lookup, &options.snapshots);

    let part = dir.write("part.ini", "");
    let main = dir.write("main.ini", "[Include]\ninclude = part.ini\n");
    workspace.add_target(&main, &dir.0).unwrap();
    workspace.add_target(&part, &dir.0).unwrap();

    workspace.release(&part);

    assert!(workspace.file_id(&part).is_some());
}
