//! Which files see each other's names, the same for references and rename:
//! the files of one package, and loose files unless they are for different games.

use std::fs;
use std::path::PathBuf;

use xxmi_core::diagnostic::Position;
use xxmi_core::lint::{ConfigLoader, LintOptions};
use xxmi_core::navigation::rename;
use xxmi_core::paths::{relative_path, resolve_path};
use xxmi_core::workspace::Workspace;

const D3DX: &str = "[Include]\ninclude_recursive = Mods\n";
const FOO: &str = "[Present]\nrun = CommandListFoo\n[CommandListFoo]\n";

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
