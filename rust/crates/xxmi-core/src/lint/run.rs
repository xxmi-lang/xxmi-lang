//! Loads files into a workspace and lints them: the CLI's `xxmi lint` and `--stdin`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::cancel::Cancelled;
use crate::document::Document;
use crate::encoding::Encoding;
use crate::lookup::Lookup;
use crate::model::analyse_while;
use crate::paths::{PathResolver, resolve_path};
use crate::workspace::{FileId, Workspace};

use super::config::ConfigLoader;
use super::file::lint_file_while;
use super::{
    FileResult, LintError, LintOptions, LintResult, Summary, collect_ini_files, skipped_for_package,
};

/// Lints files and folders.
pub fn lint_paths(paths: &[PathBuf], options: &LintOptions) -> Result<LintResult, LintError> {
    let configs = ConfigLoader::default();
    let mut workspace = workspace_for(options, PathResolver::default(), &configs);

    let mut linted = Vec::new();
    for path in paths {
        let full = resolve_path(path);
        let base = if fs::metadata(&full)?.is_dir() {
            full.clone()
        } else {
            full.parent().unwrap_or(Path::new("")).to_path_buf()
        };
        linted.push((full, base));
    }
    workspace.set_loose_root(common_folder(linted.iter().map(|(_, base)| base)));

    let mut targets = Vec::new();
    for (full, base) in linted {
        for file in collect_ini_files(&full)? {
            // Like the DLL, skip what `exclude_recursive` skips (DISABLED folders) inside a folder.
            if file != full && workspace.excluded(&file, Some(&full))? {
                continue;
            }
            targets.push(workspace.add_target(&file, &base)?);
        }
    }
    lint_targets(&workspace, &targets, options, &configs)
}

/// Lints `text` as if it were the file at `path`: the text goes into the workspace the way the
/// language server opens an editor buffer, so the namespace and the package come from `path`
/// (which doesn't have to exist). Only that file and its package's d3dx.ini includes are loaded.
pub fn lint_text(
    path: &Path,
    text: String,
    encoding: Encoding,
    options: &LintOptions,
) -> Result<LintResult, LintError> {
    let configs = ConfigLoader::default();
    let mut workspace = workspace_for(options, PathResolver::default(), &configs);
    let full = resolve_path(path);
    workspace.set_overlay(&full, text);

    let fallback = full.parent().unwrap_or(Path::new("")).to_path_buf();
    let id = workspace.add_target(&full, &fallback)?;
    workspace.file_mut(id).encoding = encoding;
    lint_targets(&workspace, &[id], options, &configs)
}

/// Lints in-memory files that never touch the host file system:
/// includes and path checks resolve against `files` only.
/// A d3dx.ini opens first, since it decides the package root of the rest.
pub fn lint_texts(
    files: &[(PathBuf, String)],
    options: &LintOptions,
    configs: &ConfigLoader,
) -> Result<LintResult, LintError> {
    lint_texts_while(files, options, configs, &|| true)
}

/// Like `lint_texts`, but asks `keep_going` while it parses and lints the files,
/// and gives up when it says no. After the first no, it must not say yes again.
pub fn lint_texts_while(
    files: &[(PathBuf, String)],
    options: &LintOptions,
    configs: &ConfigLoader,
    keep_going: &dyn Fn() -> bool,
) -> Result<LintResult, LintError> {
    let resolver = PathResolver::in_memory(files.iter().map(|(path, _)| path.as_path()));
    let mut workspace = workspace_for(options, resolver, configs);

    let mut ordered: Vec<&(PathBuf, String)> = files.iter().collect();
    ordered.sort_by_key(|(path, _)| !is_d3dx(path));
    for (path, text) in &ordered {
        let document = parsed_document(text, options.lookup, keep_going)?;
        workspace.set_document(path, document);
    }
    let full_paths: Vec<PathBuf> = files.iter().map(|(path, _)| resolve_path(path)).collect();
    workspace.set_loose_root(common_folder(full_paths.iter().filter_map(|p| p.parent())));

    let mut targets = Vec::new();
    for (path, text) in ordered {
        if !keep_going() {
            return Err(LintError::Cancelled);
        }
        let full = resolve_path(path);
        let fallback = full.parent().unwrap_or(Path::new("")).to_path_buf();
        targets.push(workspace.open_document(&full, text.clone(), &fallback)?);
    }
    lint_targets_with(&workspace, &targets, options, configs, keep_going)
}

/// The text with every parse behind it that loading the file takes:
/// the workspace itself can't be cancelled.
fn parsed_document(
    text: &str,
    lookup: &Lookup,
    keep_going: &dyn Fn() -> bool,
) -> Result<Document, Cancelled> {
    let document = Document::new_while(text, keep_going)?;
    analyse_while(&document, lookup, keep_going)?;
    Ok(document)
}

fn workspace_for(
    options: &LintOptions,
    resolver: PathResolver,
    configs: &ConfigLoader,
) -> Workspace {
    let mut workspace = Workspace::with_resolver(options.lookup, &options.snapshots, resolver);
    workspace.set_profile_override(options.profile);
    workspace.set_configs(configs.clone());
    workspace
}

/// The deepest folder that holds all of `folders`: files linted together may be one mod.
fn common_folder(folders: impl Iterator<Item = impl AsRef<Path>>) -> Option<PathBuf> {
    folders
        .map(|folder| folder.as_ref().to_path_buf())
        .reduce(|common, folder| {
            let shared = common.components().zip(folder.components());
            shared.take_while(|(a, b)| a == b).map(|(a, _)| a).collect()
        })
        .filter(|common| !common.as_os_str().is_empty())
}

fn is_d3dx(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("d3dx.ini"))
}

fn lint_targets(
    workspace: &Workspace,
    targets: &[FileId],
    options: &LintOptions,
    configs: &ConfigLoader,
) -> Result<LintResult, LintError> {
    lint_targets_with(workspace, targets, options, configs, &|| true)
}

fn lint_targets_with(
    workspace: &Workspace,
    targets: &[FileId],
    options: &LintOptions,
    configs: &ConfigLoader,
    keep_going: &dyn Fn() -> bool,
) -> Result<LintResult, LintError> {
    let mut seen: HashSet<&Path> = HashSet::new();
    let mut files = Vec::new();

    for &id in targets {
        if !keep_going() {
            return Err(LintError::Cancelled);
        }
        let file = &workspace.files()[id];
        if skipped_for_package(options, workspace.package_root(file)) {
            continue;
        }
        if !seen.insert(&file.path) {
            continue;
        }
        files.push(FileResult {
            path: file.path.clone(),
            encoding: file.encoding,
            diagnostics: lint_file_while(id, workspace, options, configs, keep_going)?,
        });
    }

    let summary = summarise(&files);
    Ok(LintResult { files, summary })
}

fn summarise(files: &[FileResult]) -> Summary {
    use crate::diagnostic::Severity;

    let mut summary = Summary {
        files: files.len(),
        ..Summary::default()
    };
    for diagnostic in files.iter().flat_map(|f| &f.diagnostics) {
        match diagnostic.severity {
            Severity::Error => summary.error += 1,
            Severity::Warning => summary.warning += 1,
            Severity::Info => summary.info += 1,
            Severity::Hint => summary.hint += 1,
        }
    }
    summary
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn lints_in_memory_files_without_touching_the_disk() {
        let files = vec![(
            PathBuf::from("/xxmi-virtual/Mods/A/mod.ini"),
            "[Resource\\Foo]\nbogus_key = 1\n".to_string(),
        )];
        let result =
            lint_texts(&files, &LintOptions::bundled(), &ConfigLoader::disabled()).unwrap();
        assert_eq!(result.files.len(), 1);
        assert!(!result.files[0].diagnostics.is_empty());
    }

    /// Lints a command list of `lines` until `keep_going` was asked `limit` times.
    /// Returns the result and how often it was asked.
    fn lint_until(limit: usize, lines: &str) -> (Result<LintResult, LintError>, usize) {
        let text = format!("[CommandListA]\n{lines}");
        let files = [(PathBuf::from("/xxmi-virtual/Mods/A/mod.ini"), text)];
        let options = LintOptions::bundled();

        let asked = Cell::new(0);
        let keep_going = || {
            asked.set(asked.get() + 1);
            asked.get() <= limit
        };
        let result = lint_texts_while(&files, &options, &ConfigLoader::disabled(), &keep_going);
        (result, asked.get())
    }

    /// Stops the lint of `lines` at points from its start to its end, parses and rules alike.
    fn assert_gives_up_anywhere(lines: &str, least_asked: usize) {
        let (result, total) = lint_until(usize::MAX, lines);
        assert!(result.is_ok());
        assert!(total > least_asked);

        for limit in (0..total).step_by(total / 20) {
            let (result, asked) = lint_until(limit, lines);
            assert!(matches!(result, Err(LintError::Cancelled)));
            assert!(asked < limit + 5, "asked {asked} times, not {limit}");
        }
    }

    #[test]
    fn gives_up_in_the_middle_of_a_file() {
        let count = 500;
        assert_gives_up_anywhere(&"$a = sin(1)\n".repeat(count), count);
    }

    #[test]
    fn gives_up_between_lines_with_syntax_errors() {
        let count = 500;
        assert_gives_up_anywhere(&"$a = 1 +\n".repeat(count), 3 * count);
    }

    #[test]
    fn gives_up_in_the_middle_of_a_line() {
        let line = format!("match_bind_flags = {}\n", "+foo ".repeat(200));
        assert_gives_up_anywhere(&line, 100);
    }
}
