//! Workspace index (docs/01-language-model.md §4):
//! loads files with the namespaces the DLL would give them, follows `[Include]` like
//! `ParseIncludedIniFiles`, and builds the symbol table.

pub mod load_order;
mod loose;
pub mod package;
mod scopes;
pub mod snapshot;
pub mod symbols;
pub mod usage;

use std::cell::{OnceCell, RefCell};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::document::Document;
use crate::encoding::{Encoding, decode_text};
use crate::glob::Glob;
use crate::lint::ConfigLoader;
use crate::lookup::Lookup;
use crate::model::{IniFile, LowerOptions, lower_ini};
use crate::paths::{PathResolver, is_below, relative_path, resolve_path};
use crate::profile::Profile;
use crate::trace;

use package::{default_excludes, find_package_root, path_namespace};
use scopes::{Scope, Scopes};
use snapshot::{Snapshots, SymbolSnapshot};
use symbols::SymbolTable;
use usage::Usage;

pub type FileId = usize;

pub struct Workspace {
    lookup: &'static Lookup,
    resolver: PathResolver,
    /// The libraries on offer; a package is checked against the one of its profile.
    snapshots: Snapshots,
    /// Wins over detecting a package's profile (`--mi-package`, `xxmi.miPackage`).
    profile_override: Option<&'static Profile>,
    /// Where a package's `xxmi.toml` names its profile.
    configs: ConfigLoader,
    /// In load order, which decides which of two duplicate sections the DLL keeps.
    files: Vec<IniFile>,
    file_ids: HashMap<PathBuf, FileId>,
    /// Package root each file was loaded under, if any.
    package_roots: HashMap<PathBuf, PathBuf>,
    /// Where each file's namespace is counted from.
    namespace_roots: HashMap<PathBuf, PathBuf>,
    /// How far up to look for what game a file in no package is for;
    /// a file outside this folder is judged from where its namespace is counted.
    loose_root: Option<PathBuf>,
    /// Files that were linted or explicitly added, as opposed to pulled in by includes.
    targets: HashSet<PathBuf>,
    loaded_packages: HashSet<PathBuf>,
    /// `exclude_recursive` globs from each loaded package's d3dx.ini `[Include]`.
    excludes: HashMap<PathBuf, Vec<Glob>>,
    default_excludes: Vec<Glob>,
    /// Files reached through `include =` (or d3dx.ini itself), which exclusions don't apply to.
    included: HashSet<PathBuf>,
    /// Namespaces that were given rather than derived from the path (d3dx.ini's ``), so a reload
    /// lowers the file the same way.
    fixed_namespaces: HashMap<PathBuf, String>,
    /// Text of files open in an editor; wins over the file on disk.
    overlays: HashMap<PathBuf, String>,
    /// Parse state of the files that have an overlay.
    documents: HashMap<PathBuf, Document>,
    /// `canonicalize` results: symlinked libraries share an editor buffer with their target.
    real_paths: RefCell<HashMap<PathBuf, PathBuf>>,
    scopes: OnceCell<Scopes>,
}

impl Workspace {
    pub fn new(lookup: &'static Lookup, snapshots: impl Into<Snapshots>) -> Self {
        Self::with_resolver(lookup, snapshots, PathResolver::default())
    }

    pub fn with_resolver(
        lookup: &'static Lookup,
        snapshots: impl Into<Snapshots>,
        resolver: PathResolver,
    ) -> Self {
        Self {
            lookup,
            resolver,
            snapshots: snapshots.into(),
            profile_override: None,
            configs: ConfigLoader::disabled(),
            files: Vec::new(),
            file_ids: HashMap::new(),
            package_roots: HashMap::new(),
            namespace_roots: HashMap::new(),
            loose_root: None,
            targets: HashSet::new(),
            loaded_packages: HashSet::new(),
            excludes: HashMap::new(),
            default_excludes: default_excludes(),
            included: HashSet::new(),
            fixed_namespaces: HashMap::new(),
            overlays: HashMap::new(),
            documents: HashMap::new(),
            real_paths: RefCell::new(HashMap::new()),
            scopes: OnceCell::new(),
        }
    }

    pub fn set_profile_override(&mut self, profile: Option<&'static Profile>) {
        self.profile_override = profile;
        self.invalidate();
    }

    /// Reads each package's `xxmi.toml` through `configs`; none is read by default.
    pub fn set_configs(&mut self, configs: ConfigLoader) {
        self.configs = configs;
        self.invalidate();
    }

    /// Takes the files below `root` as related, though each was added with its own folder as root.
    pub fn set_loose_root(&mut self, root: Option<PathBuf>) {
        self.loose_root = root;
        self.invalidate();
    }

    fn invalidate(&mut self) {
        self.scopes = OnceCell::new();
    }

    pub fn lookup(&self) -> &'static Lookup {
        self.lookup
    }

    pub fn resolver(&self) -> &PathResolver {
        &self.resolver
    }

    pub fn files(&self) -> &[IniFile] {
        &self.files
    }

    pub fn file_id(&self, path: &Path) -> Option<FileId> {
        self.file_ids.get(path).copied()
    }

    pub fn file_mut(&mut self, id: FileId) -> &mut IniFile {
        &mut self.files[id]
    }

    pub fn is_target(&self, file: &IniFile) -> bool {
        self.targets.contains(&file.path)
    }

    pub fn target_count(&self) -> usize {
        self.targets.len()
    }

    /// Whether the file can still be loaded: an editor buffer or a file on disk.
    /// An index entry goes stale when its folder is deleted,
    /// which the client may not report file by file.
    pub fn is_present(&self, file: &IniFile) -> bool {
        self.overlay_for(&file.path).is_some() || self.resolver.exists(&file.path)
    }

    /// Paths of the loaded files below `folder`.
    pub fn paths_under(&self, folder: &Path) -> Vec<PathBuf> {
        let folder = resolve_path(folder);
        self.files
            .iter()
            .map(|file| &file.path)
            .filter(|path| is_below(path, &folder))
            .cloned()
            .collect()
    }

    /// Whether `path` is in a loaded package, in the folder of a loaded file or above one.
    pub fn is_near_loaded(&self, path: &Path) -> bool {
        let mut roots = self
            .loaded_packages
            .iter()
            .chain(self.namespace_roots.values());
        roots.any(|root| path.starts_with(root)) || !self.paths_under(path).is_empty()
    }

    pub fn package_root(&self, file: &IniFile) -> Option<&Path> {
        self.package_roots.get(&file.path).map(PathBuf::as_path)
    }

    /// Registers editor-buffer text that wins over the file on disk (the CLI's `--stdin`).
    pub fn set_overlay(&mut self, path: &Path, text: String) {
        self.overlays.insert(resolve_path(path), text);
    }

    /// `set_overlay` with text that is already parsed: opening the file doesn't parse it again.
    pub fn set_document(&mut self, path: &Path, document: Document) {
        self.set_overlay(path, document.text().to_string());
        self.documents.insert(resolve_path(path), document);
    }

    /// Opens (or updates) a file from an editor buffer: the text is used instead of the disk
    /// contents until `close_document`. Re-lowers the file and follows any new includes.
    pub fn open_document(
        &mut self,
        path: &Path,
        text: String,
        fallback_root: &Path,
    ) -> io::Result<FileId> {
        let full = resolve_path(path);
        let aliases = self.aliases(&full);
        for alias in &aliases {
            self.overlays.insert(alias.clone(), text.clone());
        }
        self.overlays.insert(full.clone(), text);

        for alias in &aliases {
            self.reload(alias)?;
        }
        if let Some(id) = self.reload(&full)? {
            self.targets.insert(full);
            return Ok(id);
        }
        self.add_target(&full, fallback_root)
    }

    /// Drops the editor buffer; the file is re-read from disk (or removed if it's gone).
    /// A file that can't be read keeps the content of the buffer, and the error is returned.
    pub fn close_document(&mut self, path: &Path) -> io::Result<()> {
        let full = resolve_path(path);
        let mut paths = self.aliases(&full);
        paths.insert(0, full);

        let mut closed = Ok(());
        for path in paths {
            self.overlays.remove(&path);
            self.documents.remove(&path);
            closed = closed.and(self.reload(&path).map(|_| ()));
        }
        closed
    }

    /// Re-lowers a loaded file from its overlay or from disk (after a file-watcher event).
    /// `None` means the file isn't loaded: it never was, or it no longer exists and is removed.
    /// Any other read error leaves the last good content in place.
    /// The file moves to the end of the load order, so ids from before the call are stale:
    /// that order decides between duplicate sections.
    pub fn reload(&mut self, path: &Path) -> io::Result<Option<FileId>> {
        let full = resolve_path(path);
        let Some(id) = self.file_id(&full) else {
            return Ok(None);
        };

        let source = match self.read_text(&full) {
            Ok(source) => source,
            Err(error) if is_gone(&error) => {
                self.forget_file(id, &full);
                return Ok(None);
            }
            Err(error) => return Err(error),
        };

        let namespace_root = self.namespace_roots[&full].clone();
        let package_root = self.package_roots.get(&full).cloned();
        let namespace = self.fixed_namespaces.get(&full).cloned();
        self.remove_file(id, &full);
        let id = self.insert(
            &full,
            source,
            &namespace_root,
            package_root.as_deref(),
            namespace,
        );

        // A missing include only costs references; the file itself is fine.
        let _ = self.follow_includes(id, &namespace_root, package_root.as_deref());
        Ok(Some(id))
    }

    /// `reload`, unless the text is still the same:
    /// a file-watcher event alone is no reason to compute every scope anew.
    pub fn reload_changed(&mut self, path: &Path) -> io::Result<Option<FileId>> {
        let full = resolve_path(path);
        if let Some(id) = self.file_id(&full) {
            let loaded = &self.files[id];
            let is_same = |(text, encoding)| text == loaded.text && encoding == loaded.encoding;
            if self.read_text(&full).is_ok_and(is_same) {
                return Ok(Some(id));
            }
        }
        self.reload(&full)
    }

    /// Stops treating `path` as a file to lint, and unloads every file that nothing needs any more:
    /// one stays while it's a target, a d3dx.ini, or included by a file that stays.
    pub fn release(&mut self, path: &Path) {
        self.targets.remove(&resolve_path(path));

        let needed = self.needed_files();
        let unneeded: Vec<PathBuf> = self
            .file_ids
            .keys()
            .filter(|path| !needed.contains(*path))
            .cloned()
            .collect();

        for path in unneeded {
            self.included.remove(&path);
            if let Some(id) = self.file_id(&path) {
                self.forget_file(id, &path);
            }
        }
    }

    fn needed_files(&self) -> HashSet<PathBuf> {
        // Only a d3dx.ini has a fixed namespace.
        let roots = self.targets.iter().chain(self.fixed_namespaces.keys());
        let mut pending: Vec<PathBuf> = roots.cloned().collect();
        let mut needed = HashSet::new();

        while let Some(path) = pending.pop() {
            let Some(id) = self.file_id(&path) else {
                continue;
            };
            if needed.insert(path) {
                pending.extend(self.include_targets(id));
            }
        }
        needed
    }

    /// Other loaded paths of the same file on disk (symlinks: a library linked into `Core/` while
    /// its working copy lives elsewhere). They follow the editor buffer of any of them.
    fn aliases(&self, path: &Path) -> Vec<PathBuf> {
        let real = self.real_path(path);
        self.files
            .iter()
            .map(|file| &file.path)
            .filter(|other| other.as_path() != path && self.real_path(other) == real)
            .cloned()
            .collect()
    }

    fn real_path(&self, path: &Path) -> PathBuf {
        if let Some(real) = self.real_paths.borrow().get(path) {
            return real.clone();
        }
        let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.real_paths
            .borrow_mut()
            .insert(path.to_path_buf(), real.clone());
        real
    }

    /// Removes a file along with everything a reload would need.
    fn forget_file(&mut self, id: FileId, path: &Path) {
        self.remove_file(id, path);
        self.namespace_roots.remove(path);
        self.package_roots.remove(path);
        self.fixed_namespaces.remove(path);
        self.targets.remove(path);
    }

    fn remove_file(&mut self, id: FileId, path: &Path) {
        self.files.remove(id);
        self.file_ids.remove(path);
        for other in self.file_ids.values_mut().filter(|other| **other > id) {
            *other -= 1;
        }
        self.invalidate();
    }

    /// The snapshot of a profile's library, if the workspace was given it.
    fn library_of(&self, profile: &Profile) -> Option<&SymbolSnapshot> {
        self.snapshots
            .as_slice()
            .iter()
            .find(|snapshot| snapshot.name == profile.id)
    }

    fn scopes(&self) -> &Scopes {
        self.scopes
            .get_or_init(|| trace::span("symbols", || scopes::build(self)))
    }

    fn scope_of(&self, file: &IniFile) -> &Scope {
        let scopes = self.scopes();
        &scopes.all()[scopes.index_of(self.file_id(&file.path))]
    }

    /// The symbols of the files `file` sees (see `visible_from`),
    /// plus the library snapshot of its profile unless a loaded file provides that library.
    pub fn symbols_for(&self, file: &IniFile) -> &SymbolTable {
        &self.scope_of(file).symbols
    }

    /// `symbols_for` by package root (`None`: the files in no package that no MI is known for).
    pub fn symbols_at(&self, root: Option<&Path>) -> &SymbolTable {
        let scopes = self.scopes();
        &scopes.all()[scopes.index_at(root)].symbols
    }

    /// The profile `file` is checked against.
    pub fn profile_for(&self, file: &IniFile) -> &'static Profile {
        self.scope_of(file).profile
    }

    /// The files whose names `file` sees, itself included, in load order.
    /// This is the one rule for that, and it is mutual: these files also see the names of `file`.
    pub fn visible_from(&self, file: FileId) -> &[FileId] {
        let scopes = self.scopes();
        &scopes.all()[scopes.index_of(Some(file))].visible
    }

    /// Whether `file` got the generic profile because no MI could be detected.
    pub fn profile_is_fallback(&self, file: &IniFile) -> bool {
        self.scopes().is_fallback(self.file_id(&file.path))
    }

    /// What the references in `file`'s scope resolve to.
    pub fn usage_for(&self, file: &IniFile) -> &Usage {
        let scope = self.scope_of(file);
        scope
            .usage
            .get_or_init(|| trace::span("usage", || usage::compute(self, scope)))
    }

    /// Adds a file to lint. Its namespace comes from its path relative to the package root (or to
    /// `fallback_root` when there is none, which keeps namespaces unique within the run).
    pub fn add_target(&mut self, path: &Path, fallback_root: &Path) -> io::Result<FileId> {
        let full = resolve_path(path);
        let root = full
            .parent()
            .and_then(|dir| find_package_root(dir, &self.resolver));
        if let Some(root) = &root {
            self.load_package(root)?;
        }

        let namespace_root = root.as_deref().unwrap_or(fallback_root);
        let id = self.load(&full, namespace_root, root.as_deref(), None)?;
        self.targets.insert(full);
        self.follow_includes(id, namespace_root, root.as_deref())?;
        Ok(id)
    }

    /// Loads d3dx.ini and everything it `include`s (not `include_recursive` folders).
    pub fn load_package(&mut self, root: &Path) -> io::Result<()> {
        if !self.loaded_packages.insert(root.to_path_buf()) {
            return Ok(());
        }
        let Some(d3dx) = self.resolver.list(root).and_then(|names| {
            names
                .iter()
                .find(|n| n.to_lowercase() == "d3dx.ini")
                .cloned()
        }) else {
            return Ok(());
        };

        let id = self.load(&root.join(d3dx), root, Some(root), Some(String::new()))?;
        self.included.insert(self.files[id].path.clone());
        self.excludes
            .insert(root.to_path_buf(), exclude_globs(&self.files[id]));
        self.follow_includes(id, root, Some(root))
    }

    /// Loads what the loaded packages and files include but had to do without:
    /// files that were deleted, moved away or unreadable, and are on disk now.
    /// Returns the files whose includes still can't be read.
    pub fn load_returned(&mut self) -> Vec<(PathBuf, io::Error)> {
        let mut failed = Vec::new();
        for root in std::mem::take(&mut self.loaded_packages) {
            if let Err(error) = self.load_package(&root) {
                failed.push((root, error));
            }
        }

        // Files loaded on the way go to the end, with their own includes already followed.
        for id in 0..self.files.len() {
            let path = self.files[id].path.clone();
            let namespace_root = self.namespace_roots[&path].clone();
            let package_root = self.package_roots.get(&path).cloned();
            if let Err(error) = self.follow_includes(id, &namespace_root, package_root.as_deref()) {
                failed.push((path, error));
            }
        }
        failed
    }

    /// Whether the DLL skips `path` while walking `include_recursive` folders: a folder or file
    /// name between `base` (default: the package root) and the file matches the package's
    /// `exclude_recursive` globs (`DISABLED*` outside a package). Files reached through
    /// `include =` are never excluded. Loads the package if needed.
    pub fn excluded(&mut self, path: &Path, base: Option<&Path>) -> io::Result<bool> {
        let full = resolve_path(path);
        let root = self.package_roots.get(&full).cloned().or_else(|| {
            full.parent()
                .and_then(|dir| find_package_root(dir, &self.resolver))
        });
        if let Some(root) = &root {
            self.load_package(root)?;
        }
        Ok(self.is_excluded(&full, base))
    }

    /// `excluded` for a file whose package is already loaded.
    pub fn is_excluded(&self, path: &Path, base: Option<&Path>) -> bool {
        let full = resolve_path(path);
        if self.included.contains(&full) {
            return false;
        }

        let root = self.package_roots.get(&full).cloned().or_else(|| {
            full.parent()
                .and_then(|dir| find_package_root(dir, &self.resolver))
        });
        let from = base
            .map(Path::to_path_buf)
            .or_else(|| root.clone())
            .or_else(|| self.namespace_roots.get(&full).cloned());
        let Some(from) = from else {
            return false;
        };

        let relative = relative_path(&from, &full);
        if relative.starts_with("..") || relative.is_empty() {
            return false;
        }

        let patterns = root
            .as_ref()
            .and_then(|r| self.excludes.get(r))
            .unwrap_or(&self.default_excludes);
        relative
            .split(std::path::MAIN_SEPARATOR)
            .any(|name| patterns.iter().any(|p| p.is_match(name)))
    }

    fn load(
        &mut self,
        path: &Path,
        namespace_root: &Path,
        package_root: Option<&Path>,
        fixed_namespace: Option<String>,
    ) -> io::Result<FileId> {
        if let Some(&id) = self.file_ids.get(path) {
            return Ok(id);
        }

        let source = self.read_text(path)?;
        Ok(self.insert(path, source, namespace_root, package_root, fixed_namespace))
    }

    /// Lowers the text of a file that isn't loaded and puts it at the end of the load order.
    fn insert(
        &mut self,
        path: &Path,
        (text, encoding): (String, Encoding),
        namespace_root: &Path,
        package_root: Option<&Path>,
        fixed_namespace: Option<String>,
    ) -> FileId {
        let open = self.overlay_for(path).is_some();
        let lookup = self.lookup;
        let options = |document| LowerOptions {
            path: path.to_path_buf(),
            document,
            encoding,
            default_namespace: fixed_namespace
                .clone()
                .unwrap_or_else(|| path_namespace(path, namespace_root)),
            lookup,
        };
        let file = if open {
            let document = trace::span("parse", || self.document_for(path, text));
            trace::span("lower", || lower_ini(options(document)))
        } else {
            let document = trace::span("parse", || Document::new(text));
            trace::span("lower", || lower_ini(options(&document)))
        };

        // Anything cached was computed from the files loaded so far.
        self.invalidate();

        let id = self.files.len();
        self.files.push(file);
        self.file_ids.insert(path.to_path_buf(), id);
        self.namespace_roots
            .insert(path.to_path_buf(), namespace_root.to_path_buf());
        if let Some(root) = package_root {
            self.package_roots
                .insert(path.to_path_buf(), root.to_path_buf());
        }
        if let Some(namespace) = fixed_namespace {
            self.fixed_namespaces.insert(path.to_path_buf(), namespace);
        }
        id
    }

    /// The parsed text of an open file. Its trees outlive the edit, so the next edit only parses
    /// the sections that changed.
    fn document_for(&mut self, path: &Path, text: String) -> &Document {
        match self.documents.entry(path.to_path_buf()) {
            Entry::Occupied(entry) => {
                let document = entry.into_mut();
                document.set_text(text);
                document
            }
            Entry::Vacant(entry) => entry.insert(Document::new(text)),
        }
    }

    /// The overlay for `path` (or for another path to the same file on disk), else the file.
    fn read_text(&self, path: &Path) -> io::Result<(String, Encoding)> {
        match self.overlay_for(path) {
            Some(text) => Ok((text.clone(), Encoding::Utf8)),
            None => Ok(decode_text(&fs::read(path)?)),
        }
    }

    fn overlay_for(&self, path: &Path) -> Option<&String> {
        if let Some(text) = self.overlays.get(path) {
            return Some(text);
        }
        if self.overlays.is_empty() {
            return None;
        }

        let real = self.real_path(path);
        self.overlays
            .iter()
            .find_map(|(other, text)| (self.real_path(other) == real).then_some(text))
    }

    /// `include = ...` in `[Include...]` sections, relative to the including file's folder.
    fn follow_includes(
        &mut self,
        id: FileId,
        namespace_root: &Path,
        package_root: Option<&Path>,
    ) -> io::Result<()> {
        for found in self.include_targets(id) {
            self.included.insert(found.clone());
            if self.file_ids.contains_key(&found) {
                continue;
            }
            let included = self.load(&found, namespace_root, package_root, None)?;
            self.follow_includes(included, namespace_root, package_root)?;
        }
        Ok(())
    }

    /// Existing files named by the `include =` lines of `id`.
    fn include_targets(&self, id: FileId) -> Vec<PathBuf> {
        let file = &self.files[id];
        let dir = file.path.parent().unwrap_or(Path::new(""));

        let mut targets = Vec::new();
        for section in file
            .sections
            .iter()
            .filter(|s| s.spec.is_some_and(|s| s.name == "Include"))
        {
            for line in &section.lines {
                let (Some(key), Some(value)) = (line.scanned.key, line.scanned.value) else {
                    continue;
                };
                let value = file.slice(value);
                if file.slice(key).to_lowercase() != "include" || value.is_empty() {
                    continue;
                }
                if let Some(found) = self.resolver.resolve(dir, value)
                    && !self.resolver.is_directory(&found)
                {
                    targets.push(found);
                }
            }
        }
        targets
    }
}

/// Whether a read failed because the path names no file,
/// rather than because the file is locked, unreadable or on a flaky drive.
fn is_gone(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound
            | io::ErrorKind::NotADirectory
            | io::ErrorKind::IsADirectory
            | io::ErrorKind::InvalidFilename
    )
}

/// The `exclude_recursive` globs of d3dx.ini's `[Include]` sections.
fn exclude_globs(main: &IniFile) -> Vec<Glob> {
    let mut globs = Vec::new();
    for section in main
        .sections
        .iter()
        .filter(|s| main.slice(s.name).to_lowercase() == "include")
    {
        for line in &section.lines {
            let (Some(key), Some(value)) = (line.scanned.key, line.scanned.value) else {
                continue;
            };
            let value = main.slice(value);
            if main.slice(key).to_lowercase() == "exclude_recursive" && !value.is_empty() {
                globs.push(Glob::new(value));
            }
        }
    }
    globs
}
