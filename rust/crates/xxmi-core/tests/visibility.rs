//! Which files see each other's names, the same for diagnostics, references and rename:
//! the files of one package, and loose files unless they are for different games.

use std::fs;
use std::path::PathBuf;

use xxmi_core::diagnostic::Position;
use xxmi_core::lint::{ConfigLoader, LintOptions, lint_file};
use xxmi_core::navigation::rename;
use xxmi_core::paths::{relative_path, resolve_path};
use xxmi_core::workspace::Workspace;

const D3DX: &str = "[Include]\ninclude_recursive = Mods\n";
const FOO: &str = "[Present]\nrun = CommandListFoo\n[CommandListFoo]\n";

const ZZMI: &str = "[Present]\nrun = CommandList\\ZZMI\\SetTextures\n";
const WWMI: &str = "[Present]\nrun = CommandList\\WWMIv1\\Initialize\n";
const CALL_SHARED: &str = "run = CommandList\\Shared\\Foo\n";

const FORK_CONFIG: &str = "profile = \"zzmi-satan1c\"\n";
const FORK_ONLY_LIST: &str = "CommandList\\ZZMI\\ApplyShapekeys";

/// Files on disk, loaded in the given order; the folder is removed when the test ends.
struct Mods {
    dir: PathBuf,
    workspace: Workspace,
}

impl Mods {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("xxmi-visible-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        let options = LintOptions::bundled();
        let mut mods = Self {
            workspace: Workspace::new(options.lookup, &options.snapshots),
            dir: resolve_path(&dir),
        };
        mods.workspace.set_configs(ConfigLoader::default());
        for (path, _) in files.iter().filter(|(path, _)| path.ends_with("mod.ini")) {
            let path = mods.dir.join(path);
            mods.workspace.add_target(&path, &mods.dir).unwrap();
        }
        mods
    }

    fn id(&self, path: &str) -> usize {
        self.workspace.file_id(&self.dir.join(path)).unwrap()
    }

    fn profile(&self, path: &str) -> &'static str {
        let file = &self.workspace.files()[self.id(path)];
        self.workspace.profile_for(file).id
    }

    fn defines(&self, path: &str, list: &str) -> bool {
        let file = &self.workspace.files()[self.id(path)];
        let symbols = self.workspace.symbols_for(file);
        !symbols.sections_named(list).is_empty()
    }

    /// How often the rule reports something in the file.
    fn count(&self, path: &str, rule: &str) -> usize {
        let options = LintOptions {
            rules: Some(vec![rule.to_string()]),
            ..LintOptions::bundled()
        };
        lint_file(
            self.id(path),
            &self.workspace,
            &options,
            &ConfigLoader::default(),
        )
        .unwrap()
        .len()
    }

    /// Renames what `text` ends on in the file.
    /// Returns the edited files with their number of edits, by path.
    fn rename(&self, path: &str, text: &str, name: &str) -> Result<Vec<(String, usize)>, String> {
        let id = self.id(path);
        let position = end_of(&self.workspace.files()[id].text, text);
        let outcome = rename(&self.workspace, id, position, Some(name))?;

        let mut edited: Vec<_> = outcome
            .edits
            .iter()
            .map(|(path, edits)| {
                (
                    relative_path(&self.dir, path).replace('\\', "/"),
                    edits.len(),
                )
            })
            .collect();
        edited.sort();
        Ok(edited)
    }
}

impl Drop for Mods {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn end_of(text: &str, part: &str) -> Position {
    let before = &text[..text.find(part).unwrap() + part.len()];
    let line = before.rsplit('\n').next().unwrap();
    Position {
        line: before.matches('\n').count() as u32,
        character: line.len() as u32,
    }
}

fn edited<const N: usize>(files: [(&str, usize); N]) -> Result<Vec<(String, usize)>, String> {
    Ok(files.map(|(path, count)| (path.to_string(), count)).into())
}

/// Every file is a mod in the `Shared` namespace.
fn shared(parts: &[&str]) -> String {
    format!("namespace = Shared\n{}", parts.concat())
}

#[test]
fn a_rename_stays_in_its_package() {
    // Without a `namespace =`, the same path in two packages is the same namespace.
    let caller = "[Present]\nrun = CommandList\\Mods\\U\\mod.ini\\Foo\n";
    let mods = Mods::new(
        "packages",
        &[
            ("ZZMI/d3dx.ini", D3DX),
            ("ZZMI/Mods/U/mod.ini", FOO),
            ("ZZMI/Mods/V/mod.ini", caller),
            ("WWMI/d3dx.ini", D3DX),
            ("WWMI/Mods/U/mod.ini", FOO),
        ],
    );

    assert_eq!(
        mods.rename("ZZMI/Mods/U/mod.ini", "[CommandListFoo", "Bar"),
        edited([("ZZMI/Mods/U/mod.ini", 2), ("ZZMI/Mods/V/mod.ini", 1)])
    );
    assert_eq!(
        mods.rename("WWMI/Mods/U/mod.ini", "[CommandListFoo", "Bar"),
        edited([("WWMI/Mods/U/mod.ini", 2)])
    );
}

#[test]
fn a_rename_never_crosses_between_a_package_and_a_loose_mod() {
    let foo = shared(&[FOO]);
    let mods = Mods::new(
        "package-loose",
        &[
            ("ZZMI/d3dx.ini", D3DX),
            ("ZZMI/Mods/U/mod.ini", &foo),
            ("Loose/mod.ini", &foo),
        ],
    );

    for path in ["ZZMI/Mods/U/mod.ini", "Loose/mod.ini"] {
        let found = mods.rename(path, "[CommandListFoo", "Bar");
        assert_eq!(found, edited([(path, 2)]));
    }
}

#[test]
fn duplicates_only_count_among_files_that_see_each_other() {
    let section = "[ResourcePos]\nfilename = a.buf\n";
    let (zzmi, wwmi) = (shared(&[ZZMI, section]), shared(&[WWMI, section]));
    let mods = Mods::new("dup-games", &[("A/mod.ini", &zzmi), ("B/mod.ini", &wwmi)]);
    assert_eq!(mods.count("A/mod.ini", "XM107"), 0);
    assert_eq!(mods.count("B/mod.ini", "XM107"), 0);

    let mods = Mods::new("dup-game", &[("A/mod.ini", &zzmi), ("B/mod.ini", &zzmi)]);
    assert_eq!(mods.count("B/mod.ini", "XM107"), 1);

    let neutral = shared(&[section]);
    let files = [
        ("A/mod.ini", zzmi.as_str()),
        ("B/mod.ini", &wwmi),
        ("C/mod.ini", &neutral),
    ];
    let mods = Mods::new("dup-neutral", &files);
    assert_eq!(mods.count("B/mod.ini", "XM107"), 0);
    assert_eq!(mods.count("C/mod.ini", "XM107"), 1);
}

#[test]
fn a_locked_global_only_binds_files_that_see_it() {
    let locked = shared(&[ZZMI, "[Constants]\nglobal locked $x = 1\n"]);
    let again = "[Constants]\nglobal $x = 2\n";
    let (zzmi, wwmi) = (shared(&[ZZMI, again]), shared(&[WWMI, again]));

    let mods = Mods::new(
        "lock-games",
        &[("A/mod.ini", &locked), ("B/mod.ini", &wwmi)],
    );
    assert_eq!(mods.count("B/mod.ini", "XM211"), 0);

    let mods = Mods::new("lock-game", &[("A/mod.ini", &locked), ("B/mod.ini", &zzmi)]);
    assert_eq!(mods.count("B/mod.ini", "XM211"), 1);
}

#[test]
fn a_copy_only_hides_a_stride_from_files_that_see_it() {
    let mesh = "[TextureOverrideBody]\nhash = 12345678\noverride_vertex_count = 10\n\
                override_byte_stride = 40\nvb0 = ResourcePos\n\
                [ResourcePos]\ntype = Buffer\nstride = 32\nfilename = a.buf\n";
    let copy = "ResourcePos = copy ResourceOther\n[ResourceOther]\n";
    let mesh = shared(&[ZZMI, mesh]);
    let (zzmi, wwmi) = (shared(&[ZZMI, copy]), shared(&[WWMI, copy]));

    let mods = Mods::new("copy-games", &[("A/mod.ini", &mesh), ("B/mod.ini", &wwmi)]);
    assert_eq!(mods.count("A/mod.ini", "XM306"), 1);

    let mods = Mods::new("copy-game", &[("A/mod.ini", &mesh), ("B/mod.ini", &zzmi)]);
    assert_eq!(mods.count("A/mod.ini", "XM306"), 0);
}

#[test]
fn a_fork_and_its_base_importer_share_names_but_not_libraries() {
    let caller = format!("{ZZMI}{CALL_SHARED}");
    let library = shared(&[ZZMI, "[CommandListFoo]\n"]);
    let mods = Mods::new(
        "fork",
        &[
            ("A/xxmi.toml", FORK_CONFIG),
            ("A/mod.ini", &caller),
            ("B/mod.ini", &library),
            ("C/mod.ini", WWMI),
        ],
    );

    assert_eq!(mods.count("A/mod.ini", "XM206"), 0);
    assert_eq!(mods.count("B/mod.ini", "XM205"), 0);
    assert_eq!(
        mods.rename("A/mod.ini", "Shared\\Foo", "Bar"),
        edited([("A/mod.ini", 1), ("B/mod.ini", 1)])
    );
    assert!(!mods.defines("C/mod.ini", "CommandList\\Shared\\Foo"));

    assert_eq!(mods.profile("A/mod.ini"), "zzmi-satan1c");
    assert_eq!(mods.profile("B/mod.ini"), "zzmi");
    assert!(mods.defines("A/mod.ini", FORK_ONLY_LIST));
    assert!(!mods.defines("B/mod.ini", FORK_ONLY_LIST));
}

#[test]
fn a_file_without_evidence_joins_a_game_with_two_profiles() {
    let plain = "[Constants]\n";
    let fork = [("A/xxmi.toml", FORK_CONFIG), ("A/mod.ini", plain)];
    let base = [
        ("B/xxmi.toml", "profile = \"zzmi\"\n"),
        ("B/mod.ini", plain),
    ];
    let undecided = [("P/mod.ini", plain)];

    let mods = Mods::new("join-fork", &[&fork[..], &undecided].concat());
    assert_eq!(mods.profile("P/mod.ini"), "zzmi-satan1c");

    let mods = Mods::new("join-base", &[&fork[..], &base, &undecided].concat());
    assert_eq!(mods.profile("P/mod.ini"), "zzmi");
}

#[test]
fn a_rename_respects_the_names_every_edited_file_sees() {
    let zzmi = shared(&[ZZMI, "run = CommandListFoo\n[CommandListFoo]\n"]);
    let wwmi = shared(&[WWMI, "run = CommandListBar\n[CommandListBar]\n"]);
    let neutral = format!("[Present]\n{CALL_SHARED}run = CommandList\\Shared\\Bar\n");
    let files = [
        ("A/mod.ini", zzmi.as_str()),
        ("B/mod.ini", &wwmi),
        ("N/mod.ini", &neutral),
    ];
    let mods = Mods::new("conflict", &files);

    assert!(mods.rename("A/mod.ini", "[CommandListFoo", "Bar").is_err());
    assert_eq!(
        mods.rename("A/mod.ini", "[CommandListFoo", "Free"),
        edited([("A/mod.ini", 2), ("N/mod.ini", 1)])
    );

    // Without a file that sees both, the other game's name is free.
    let mods = Mods::new("no-conflict", &files[..2]);
    assert_eq!(
        mods.rename("A/mod.ini", "[CommandListFoo", "Bar"),
        edited([("A/mod.ini", 2)])
    );
}

#[test]
fn a_variable_rename_respects_the_names_every_edited_file_sees() {
    let zzmi = shared(&[ZZMI, "[Constants]\nglobal $x = 0\n"]);
    let wwmi = shared(&[WWMI, "[Constants]\nglobal $y = 0\n"]);
    let neutral = "[Present]\nif $\\Shared\\x == $\\Shared\\y\nendif\n";
    let mods = Mods::new(
        "variables",
        &[
            ("A/mod.ini", &zzmi),
            ("B/mod.ini", &wwmi),
            ("N/mod.ini", neutral),
        ],
    );

    assert!(mods.rename("A/mod.ini", "global $x", "Y").is_err());
    assert_eq!(
        mods.rename("A/mod.ini", "global $x", "z"),
        edited([("A/mod.ini", 1), ("N/mod.ini", 1)])
    );
}
