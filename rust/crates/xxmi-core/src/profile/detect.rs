//! Which profile a package targets, when neither the user's setting nor `xxmi.toml` says.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::model::IniFile;
use crate::paths::PathResolver;
use crate::workspace::snapshot::SymbolSnapshot;

use super::{PROFILES, Profile, by_id, generic};

/// What is known about one package.
pub struct Evidence<'a> {
    pub root: &'a Path,
    pub resolver: &'a PathResolver,
    pub files: &'a [&'a IniFile],
    /// The libraries on offer: references are matched against their namespaces.
    pub snapshots: &'a [SymbolSnapshot],
}

/// The package's folder, then what its files reference, else the generic profile.
pub fn detect(evidence: &Evidence) -> &'static Profile {
    let base = from_layout(evidence)
        .or_else(|| from_references(evidence))
        .unwrap_or_else(generic);
    with_fork(base, evidence.files, evidence.snapshots)
}

/// The profile whose library some references name.
#[derive(Debug, Clone, Copy, Default)]
pub enum Owner {
    /// The references name no library that belongs to one profile only.
    #[default]
    Unknown,
    One(&'static Profile),
    Several,
}

impl Owner {
    /// The owner of this evidence and `other` together.
    pub fn merge(self, other: Self) -> Self {
        if self.covers(other) {
            self
        } else if other.covers(self) {
            other
        } else {
            Self::Several
        }
    }

    /// Whether merging `other` into this changes nothing.
    pub fn covers(self, other: Self) -> bool {
        match (self, other) {
            (Self::Several, _) | (_, Self::Unknown) => true,
            // A base importer also stands for its forks: they are one game.
            (Self::One(a), Self::One(b)) => a.id == b.id || a.id == b.mi_id(),
            _ => false,
        }
    }

    pub fn is_unknown(self) -> bool {
        matches!(self, Self::Unknown)
    }
}

/// A package folder named after the MI (`.../ZZMI/d3dx.ini`), or one holding `Core/<MI>/`.
/// Only profiles with a library match: a folder called `XXMI` says nothing about the game.
fn from_layout(evidence: &Evidence) -> Option<&'static Profile> {
    let named = evidence
        .root
        .file_name()
        .and_then(|name| by_id(&name.to_string_lossy()))
        .filter(|profile| profile.snapshot.is_some() && profile.id == profile.mi_id());
    named.or_else(|| core_library(evidence.root, evidence.resolver))
}

fn core_library(root: &Path, resolver: &PathResolver) -> Option<&'static Profile> {
    let core = child_named(root, "core", resolver)?;
    PROFILES
        .iter()
        .filter(|p| p.snapshot.is_some() && p.id == p.mi_id())
        .find(|p| child_named(&core, p.id, resolver).is_some())
}

/// The path of the entry of `dir` called `name`, in any letter case.
fn child_named(dir: &Path, name: &str, resolver: &PathResolver) -> Option<std::path::PathBuf> {
    let names = resolver.list(dir)?;
    let found = names.iter().find(|n| n.eq_ignore_ascii_case(name))?;
    Some(dir.join(found))
}

/// The one profile whose library owns every namespace the package's references name, if the
/// references point at exactly one.
fn from_references(evidence: &Evidence) -> Option<&'static Profile> {
    let owners = namespace_owners(evidence.snapshots);
    let owner = evidence
        .files
        .iter()
        .map(|file| owner_of(file, &owners))
        .fold(Owner::Unknown, Owner::merge);

    match owner {
        Owner::One(profile) => Some(profile),
        Owner::Unknown | Owner::Several => None,
    }
}

/// Whose library the references of one file name.
pub fn owner_of(file: &IniFile, owners: &NamespaceOwners) -> Owner {
    file.references
        .iter()
        .filter_map(|reference| library_namespace(&reference.text))
        .filter_map(
            |namespace| match owners.get(&namespace.to_lowercase())?.as_slice() {
                [owner] => by_id(owner),
                _ => None,
            },
        )
        .fold(Owner::Unknown, |found, profile| {
            found.merge(Owner::One(profile))
        })
}

/// `base`, or its fork when `files` use an export only the fork has.
pub fn with_fork(
    base: &'static Profile,
    files: &[&IniFile],
    snapshots: &[SymbolSnapshot],
) -> &'static Profile {
    from_fork_references(files, snapshots, base).unwrap_or(base)
}

/// A reference to an export unique to a fork distinguishes it from its base importer.
fn from_fork_references(
    files: &[&IniFile],
    snapshots: &[SymbolSnapshot],
    base: &Profile,
) -> Option<&'static Profile> {
    let fork = PROFILES
        .iter()
        .find(|profile| profile.id != base.id && profile.mi_id() == base.id)?;
    let base_snapshot = snapshots.iter().find(|s| s.name == base.id)?;
    let fork_snapshot = snapshots.iter().find(|s| s.name == fork.id)?;

    let mut references: HashSet<String> = files
        .iter()
        .flat_map(|file| &file.references)
        .filter(|reference| library_namespace(&reference.text).is_some())
        .map(|reference| reference.text.to_lowercase())
        .collect();

    for name in snapshot_names(base_snapshot) {
        references.remove(&name.to_lowercase());
    }

    snapshot_names(fork_snapshot)
        .any(|name| references.contains(&name.to_lowercase()))
        .then_some(fork)
}

fn snapshot_names(snapshot: &SymbolSnapshot) -> impl Iterator<Item = &str> {
    snapshot
        .sections
        .iter()
        .map(|section| section.qualified_name.as_str())
        .chain(
            snapshot
                .variables
                .iter()
                .map(|variable| variable.key.as_str()),
        )
}

/// Snapshot names by lower-cased namespace.
pub type NamespaceOwners<'a> = HashMap<String, Vec<&'a str>>;

pub fn namespace_owners(snapshots: &[SymbolSnapshot]) -> NamespaceOwners<'_> {
    let mut owners = NamespaceOwners::new();
    for snapshot in snapshots {
        // Only the base contributes namespace evidence for a shared importer.
        if by_id(&snapshot.name).is_some_and(|profile| profile.id != profile.mi_id()) {
            continue;
        }

        for namespace in &snapshot.namespaces {
            let list = owners.entry(namespace.to_lowercase()).or_default();
            if !list.contains(&snapshot.name.as_str()) {
                list.push(&snapshot.name);
            }
        }
    }
    owners
}

/// `ns` of `Prefix\ns\Name` and `$\ns\name`: a reference that names a namespace.
fn library_namespace(text: &str) -> Option<&str> {
    let mut parts = text.split('\\');
    let (_, namespace, _) = (parts.next()?, parts.next()?, parts.next()?);
    Some(namespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespace_is_the_middle_part_of_a_qualified_reference() {
        assert_eq!(library_namespace("CommandList\\WWMI\\Run"), Some("WWMI"));
        assert_eq!(library_namespace("$\\srmi\\x"), Some("srmi"));
        assert_eq!(library_namespace("$local"), None);
        assert_eq!(library_namespace("Resource\\Foo"), None);
    }
}
