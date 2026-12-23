//! The profile of each file that sits in no package: the nearest evidence decides.
//! A file's own references come first, then those under its folder,
//! then those under each folder above. So mods of several games can share a workspace.
//! A file that is still undecided takes the game of all the others, if they agree on one.

use std::collections::HashMap;
use std::path::Path;

use crate::model::IniFile;
use crate::profile::{Owner, Profile, generic, namespace_owners, owner_of, with_fork};

use super::scopes::{ProfileChoice, configured_profile};
use super::{FileId, Workspace};

/// The profile of each file in `ids`, in the same order.
pub(super) fn choose(workspace: &Workspace, ids: &[FileId]) -> Vec<ProfileChoice> {
    if let Some(forced) = workspace.profile_override {
        return vec![ProfileChoice::given(forced); ids.len()];
    }

    let evidence = Evidence::collect(workspace, ids);
    let mut choices: Vec<ProfileChoice> = ids
        .iter()
        .zip(&evidence.files)
        .map(|(&id, &own)| {
            let file = &workspace.files[id];
            match configured_profile(workspace, folder_of(file)) {
                Some(profile) => ProfileChoice::given(profile),
                None => ProfileChoice::detected(evidence.nearest(workspace, file, own)),
            }
        })
        .collect();

    share_the_only_game(&evidence, &mut choices);
    switch_to_forks(workspace, ids, &mut choices);
    choices
}

/// Whose libraries the loose files reference.
struct Evidence<'a> {
    /// Per file, in the order they were given.
    files: Vec<Owner>,
    /// Per folder, over every file below it; a folder without evidence is absent.
    folders: HashMap<&'a Path, Owner>,
}

impl<'a> Evidence<'a> {
    fn collect(workspace: &'a Workspace, ids: &[FileId]) -> Self {
        let owners = namespace_owners(workspace.snapshots.as_slice());
        let mut evidence = Self {
            files: Vec::with_capacity(ids.len()),
            folders: HashMap::new(),
        };

        for &id in ids {
            let file = &workspace.files[id];
            let owner = owner_of(file, &owners);
            evidence.files.push(owner);
            evidence.add_to_folders(folder_of(file), owner);
        }
        evidence
    }

    fn add_to_folders(&mut self, folder: &'a Path, owner: Owner) {
        if owner.is_unknown() {
            return;
        }

        for ancestor in folder.ancestors() {
            let known = self.folders.entry(ancestor).or_default();
            // The folders above already cover whatever this one does:
            // stopping here keeps many files in one tree from walking it to the top each.
            if known.covers(owner) {
                return;
            }
            *known = known.merge(owner);
        }
    }

    fn nearest(&self, workspace: &Workspace, file: &IniFile, own: Owner) -> &'static Profile {
        let decisive = if own.is_unknown() {
            levels(workspace, file)
                .find_map(|folder| self.folders.get(folder).copied())
                .unwrap_or_default()
        } else {
            own
        };

        match decisive {
            Owner::One(profile) => profile,
            Owner::Unknown | Owner::Several => generic(),
        }
    }
}

/// The folders to look for evidence in, nearest first:
/// from the file's own up to the folder it was loaded from.
/// A file included from outside that folder skips straight to it.
fn levels<'a>(workspace: &'a Workspace, file: &'a IniFile) -> impl Iterator<Item = &'a Path> {
    let folder = folder_of(file);
    let last = workspace
        .loose_root
        .as_deref()
        .filter(|root| folder.starts_with(root))
        .or_else(|| {
            workspace
                .namespace_roots
                .get(&file.path)
                .map(|p| p.as_path())
        })
        .unwrap_or(folder);

    let between = match folder.strip_prefix(last) {
        Ok(relative) => relative.components().count(),
        Err(_) => 0,
    };
    folder.ancestors().take(between + 1).chain([last])
}

/// A setting speaks for its file whatever the file references.
fn share_the_only_game(evidence: &Evidence, choices: &mut [ProfileChoice]) {
    let games = evidence.files.iter().zip(choices.iter());
    let found = games.fold(Owner::Unknown, |found, (&own, choice)| {
        found.merge(if choice.detected {
            own
        } else {
            game_of(choice.profile)
        })
    });
    let Owner::One(game) = found else {
        return;
    };

    for choice in choices.iter_mut().filter(|choice| choice.by_fallback()) {
        *choice = ProfileChoice::detected(game);
    }
}

fn game_of(profile: &'static Profile) -> Owner {
    if std::ptr::eq(profile, generic()) {
        Owner::Unknown
    } else {
        Owner::One(profile)
    }
}

/// A fork's export used in one file speaks for every file detected as its base importer.
fn switch_to_forks(workspace: &Workspace, ids: &[FileId], choices: &mut [ProfileChoice]) {
    let mut detected: HashMap<&str, Vec<usize>> = HashMap::new();
    for (position, choice) in choices.iter().enumerate().filter(|(_, c)| c.detected) {
        detected
            .entry(choice.profile.id)
            .or_default()
            .push(position);
    }

    for positions in detected.into_values() {
        let files: Vec<&IniFile> = positions
            .iter()
            .map(|&position| &workspace.files[ids[position]])
            .collect();
        let base = choices[positions[0]].profile;
        let profile = with_fork(base, &files, workspace.snapshots.as_slice());

        for position in positions {
            choices[position].profile = profile;
        }
    }
}

fn folder_of(file: &IniFile) -> &Path {
    file.path.parent().unwrap_or(Path::new(""))
}
