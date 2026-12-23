//! File-watcher events: files and folders that changed, went away or came back.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use xxmi_core::lint::collect_below;

use super::{Server, WARNING};
use crate::lsp::uri::uri_to_path;

/// A path the client reported, and whether any of its events was a creation.
pub struct FileEvent {
    pub uri: String,
    pub created: bool,
}

impl Server<'_> {
    /// One notification is one batch with a single refresh:
    /// unpacking an archive reports hundreds of created files at once.
    pub fn files_changed(&mut self, events: Vec<FileEvent>) {
        let mut events = merged(events);
        events.retain(|event| !self.is_unrelated(&uri_to_path(&event.uri)));
        self.drop_covered_folders(&mut events);
        if events.is_empty() {
            return;
        }
        self.workspace.resolver().forget_listings();

        let mut refresh = false;
        let mut appeared = Vec::new();
        for event in events {
            refresh |= is_watched_file(&event.uri);
            // The editor buffer wins.
            if self.documents.get(&event.uri).is_none() {
                refresh |= self.reload_changed(&event, &mut appeared);
            }
        }

        self.index_appeared(&appeared);
        if refresh {
            self.publish(false);
        }
    }

    /// Re-reads what is loaded at or below the path, and notes a path that isn't loaded yet.
    /// Returns whether anything was found.
    fn reload_changed(&mut self, event: &FileEvent, appeared: &mut Vec<PathBuf>) -> bool {
        let path = uri_to_path(&event.uri);
        if self.reload(&path).is_some() {
            return true;
        }

        // A file needn't be created to be new: one that came back may be reported as changed.
        let (reloaded, is_new) = if path.is_file() {
            (false, is_watched_file(&event.uri))
        } else {
            let reloaded = self.reload_below(&path);
            (reloaded, event.created && path.is_dir())
        };
        if is_new {
            appeared.push(path);
        }
        reloaded || is_new
    }

    /// A workspace folder too broad to index also reports what goes on everywhere else in it.
    fn is_unrelated(&self, path: &Path) -> bool {
        self.roots.is_only_in_broad(path) && !self.workspace.is_near_loaded(path)
    }

    /// Drops the created folders inside another created one, whose scan covers them.
    /// Not across workspace folders: each file is loaded from the nearest one.
    fn drop_covered_folders(&self, events: &mut Vec<FileEvent>) {
        let created: HashSet<PathBuf> = events
            .iter()
            .filter(|event| event.created && !is_watched_file(&event.uri))
            .map(|event| uri_to_path(&event.uri))
            .filter(|path| path.is_dir())
            .collect();

        events.retain(|event| {
            let path = uri_to_path(&event.uri);
            let mut outer = path.ancestors().skip(1);
            let is_covered = created.contains(&path)
                && outer.any(|folder| {
                    created.contains(folder)
                        && self.roots.nearest(folder) == self.roots.nearest(&path)
                });
            !is_covered
        });
    }

    /// Re-reads the indexed files under a folder, which drops those that are gone.
    /// The client reports a deleted folder as one event for the folder:
    /// its `.ini` files are not reported one by one.
    fn reload_below(&mut self, folder: &Path) -> bool {
        let files = self.workspace.paths_under(folder);
        for file in &files {
            self.reload(file);
        }
        !files.is_empty()
    }

    /// Loads what the startup index would have loaded.
    fn index_appeared(&mut self, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }

        // Goes first, so a file its package includes is loaded as part of the package.
        for (path, error) in self.workspace.load_returned() {
            let message = format!(
                "xxmi-lsp: could not load everything {} includes: {error}",
                path.display()
            );
            self.log(WARNING, message);
        }

        for path in paths {
            let Some(root) = self.roots.nearest(path).map(Path::to_path_buf) else {
                continue;
            };
            self.index_files(path, &root, collect_below(&root, path));
        }
    }
}

/// One event per uri, in order of first appearance.
/// A folder moved away and back within a batch is reported as deleted, then created.
fn merged(events: Vec<FileEvent>) -> Vec<FileEvent> {
    let created: HashSet<String> = events
        .iter()
        .filter(|event| event.created)
        .map(|event| event.uri.clone())
        .collect();

    let mut seen = HashSet::new();
    events
        .into_iter()
        .filter(|event| seen.insert(event.uri.clone()))
        .map(|event| FileEvent {
            created: created.contains(&event.uri),
            uri: event.uri,
        })
        .collect()
}

/// The files the client's `**/*.{ini,toml}` watcher reports; any other path may be a folder.
fn is_watched_file(uri: &str) -> bool {
    let lower = uri.to_lowercase();
    lower.ends_with(".ini") || lower.ends_with(".toml")
}
