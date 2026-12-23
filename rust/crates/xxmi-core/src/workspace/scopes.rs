//! Which files see each other's names, and the library each file is checked against.
//! A package has one scope: its files see each other and no file outside it.
//! Files that sit in no package have one scope per profile, since each profile has its own library.
//! They see the files for the same game, whatever the profile, and those no game was found for;
//! the latter see every file in no package.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::model::IniFile;
use crate::profile::{Evidence, Profile, detect, generic};

use super::package::is_core_file;
use super::snapshot::SymbolSnapshot;
use super::symbols::SymbolTable;
use super::usage::Usage;
use super::{FileId, Workspace, loose};

/// The scope of the loose files no game was found for. It exists even when it has no files.
const UNDETECTED: usize = 0;

/// The files in no package that have the same profile.
type LooseGroup = (&'static Profile, Vec<FileId>);

pub struct Scope {
    pub profile: &'static Profile,
    pub symbols: SymbolTable,
    /// The files whose declarations are in `symbols`, in load order.
    /// Visibility is mutual: these are also the files that can refer to the scope's own.
    pub visible: Vec<FileId>,
    /// Computed on demand: only the scopes of linted files need it.
    pub usage: OnceCell<Usage>,
}

#[derive(Clone, Copy)]
pub struct ProfileChoice {
    pub profile: &'static Profile,
    /// Neither the user's setting nor `xxmi.toml` names the profile.
    pub detected: bool,
}

impl ProfileChoice {
    pub fn given(profile: &'static Profile) -> Self {
        Self {
            profile,
            detected: false,
        }
    }

    pub fn detected(profile: &'static Profile) -> Self {
        Self {
            profile,
            detected: true,
        }
    }

    /// The profile is the generic one because nothing picked an MI, not because it was chosen.
    pub fn by_fallback(self) -> bool {
        self.detected && std::ptr::eq(self.profile, generic())
    }
}

pub struct Scopes {
    all: Vec<Scope>,
    /// Where each file's scope is in `all`.
    by_file: Vec<usize>,
    by_package: HashMap<PathBuf, usize>,
    by_fallback: HashSet<FileId>,
}

impl Scopes {
    pub fn all(&self) -> &[Scope] {
        &self.all
    }

    pub fn index_of(&self, file: Option<FileId>) -> usize {
        file.and_then(|id| self.by_file.get(id).copied())
            .unwrap_or(UNDETECTED)
    }

    pub fn index_at(&self, root: Option<&Path>) -> usize {
        root.and_then(|root| self.by_package.get(root).copied())
            .unwrap_or(UNDETECTED)
    }

    pub fn is_fallback(&self, file: Option<FileId>) -> bool {
        file.is_some_and(|id| self.by_fallback.contains(&id))
    }

    fn add(&mut self, files: &[FileId], scope: Scope) -> usize {
        let index = self.all.len();
        for &id in files {
            self.by_file[id] = index;
        }
        self.all.push(scope);
        index
    }

    fn note_fallback(&mut self, choice: ProfileChoice, files: &[FileId]) {
        if choice.by_fallback() {
            self.by_fallback.extend(files);
        }
    }
}

pub(super) fn build(workspace: &Workspace) -> Scopes {
    let mut loose = Vec::new();
    let mut packages: HashMap<&Path, Vec<FileId>> = HashMap::new();

    for (id, file) in workspace.files.iter().enumerate() {
        match workspace.package_roots.get(&file.path) {
            Some(root) => packages.entry(root).or_default().push(id),
            None => loose.push(id),
        }
    }

    let mut scopes = Scopes {
        all: Vec::new(),
        by_file: vec![UNDETECTED; workspace.files.len()],
        by_package: HashMap::new(),
        by_fallback: HashSet::new(),
    };
    add_loose(&mut scopes, workspace, &loose);
    for (root, files) in packages {
        add_package(&mut scopes, workspace, root, files);
    }
    scopes
}

fn add_loose(scopes: &mut Scopes, workspace: &Workspace, ids: &[FileId]) {
    let undetected = workspace.profile_override.unwrap_or_else(generic);
    let mut groups: Vec<LooseGroup> = vec![(undetected, Vec::new())];

    for (&id, choice) in ids.iter().zip(loose::choose(workspace, ids)) {
        scopes.note_fallback(choice, &[id]);
        match groups.iter_mut().find(|(p, _)| p.id == choice.profile.id) {
            Some((_, files)) => files.push(id),
            None => groups.push((choice.profile, vec![id])),
        }
    }

    for (index, (profile, files)) in groups.iter().enumerate() {
        let visible = visible_to(&groups, index);
        scopes.add(files, scope(workspace, None, profile, visible));
    }
}

/// The files that the ones of `groups[index]` see, in load order.
fn visible_to(groups: &[LooseGroup], index: usize) -> Vec<FileId> {
    let (profile, files) = &groups[index];
    if files.is_empty() {
        return Vec::new();
    }

    let mut visible: Vec<FileId> = groups
        .iter()
        .enumerate()
        .filter(|(other, (p, _))| {
            index == UNDETECTED || *other == UNDETECTED || p.mi_id() == profile.mi_id()
        })
        .flat_map(|(_, (_, files))| files)
        .copied()
        .collect();
    visible.sort_unstable();
    visible
}

fn add_package(scopes: &mut Scopes, workspace: &Workspace, root: &Path, files: Vec<FileId>) {
    let choice = package_profile(workspace, root, &files);
    scopes.note_fallback(choice, &files);

    let scope = scope(workspace, Some(root), choice.profile, files.clone());
    let index = scopes.add(&files, scope);
    scopes.by_package.insert(root.to_path_buf(), index);
}

fn scope(
    workspace: &Workspace,
    root: Option<&Path>,
    profile: &'static Profile,
    visible: Vec<FileId>,
) -> Scope {
    let mut symbols = SymbolTable::new(workspace.lookup);
    for &id in &visible {
        symbols.add_file(id, &workspace.files[id]);
    }

    if let Some(snapshot) = workspace
        .library_of(profile)
        .filter(|snapshot| !has_local_library(workspace, root, &visible, snapshot))
    {
        symbols.add_snapshot(snapshot);
    }

    Scope {
        profile,
        symbols,
        visible,
        usage: OnceCell::new(),
    }
}

// A local package's library is authoritative. A mod can share its namespace without replacing it.
fn has_local_library(
    workspace: &Workspace,
    root: Option<&Path>,
    files: &[FileId],
    snapshot: &SymbolSnapshot,
) -> bool {
    let Some(root) = root else {
        return false;
    };
    files.iter().any(|&id| {
        let file = &workspace.files[id];
        is_core_file(&file.path, root)
            && snapshot
                .namespaces
                .iter()
                .any(|ns| ns.eq_ignore_ascii_case(&file.namespace))
    })
}

fn package_profile(workspace: &Workspace, root: &Path, ids: &[FileId]) -> ProfileChoice {
    if let Some(forced) = workspace.profile_override {
        return ProfileChoice::given(forced);
    }
    if let Some(configured) = configured_profile(workspace, root) {
        return ProfileChoice::given(configured);
    }

    let files: Vec<&IniFile> = ids.iter().map(|&id| &workspace.files[id]).collect();
    ProfileChoice::detected(detect(&Evidence {
        root,
        resolver: &workspace.resolver,
        files: &files,
        snapshots: workspace.snapshots.as_slice(),
    }))
}

/// The `profile` of the `xxmi.toml` at or above `dir`.
/// A broken `xxmi.toml` is reported by the lint run, not here.
pub(super) fn configured_profile(workspace: &Workspace, dir: &Path) -> Option<&'static Profile> {
    workspace.configs.for_directory(dir).ok()?.profile
}
