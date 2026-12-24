//! CST to model lowering. Structure comes from the DLL-faithful line scanner;
//! meaning within lines (references, declarations, statement kinds) comes from tree-sitter,
//! run on each section separately. Never fails on file content.

use std::path::PathBuf;

use crate::cancel::{Cancelled, run_to_end};
use crate::document::{Chunk, Document};
use crate::encoding::Encoding;
use crate::lookup::Lookup;
use crate::parse::SyntaxIssue;
use crate::scan::{ScannedIni, ScannedLine, Span};
use crate::spec::{SectionKind, SpecSection};

use super::collect::analyse_chunk;
use super::types::{
    IniFile, Issue, LineModel, Reference, SectionModel, SymbolKind, Usage, VariableDeclaration,
};

pub struct LowerOptions<'a> {
    pub path: PathBuf,
    pub document: &'a Document,
    pub encoding: Encoding,
    /// Namespace the DLL gives the file when it has no `namespace =`: its path relative to
    /// the 3DMigoto folder with `\` separators, or '' for the main d3dx.ini.
    pub default_namespace: String,
    pub lookup: &'a Lookup,
}

pub fn lower_ini(options: LowerOptions) -> IniFile {
    let LowerOptions {
        path,
        document: doc,
        encoding,
        default_namespace,
        lookup,
    } = options;
    let scan = doc.scan();
    let text = doc.text();

    let mut preamble = line_models(text, &scan.preamble, false);
    let namespace = declared_namespace(text, &preamble).unwrap_or(default_namespace);
    let mut sections = section_models(text, scan, &namespace, lookup);

    let mut references = Vec::new();
    let mut usages = Vec::new();
    let mut variables = Vec::new();
    let mut preamble_issues = Vec::new();
    if let Some(chunk) = doc.preamble_chunk() {
        let mut target = ChunkTarget::new(None, 0, &mut preamble, &mut preamble_issues);
        analyse(
            text,
            chunk,
            &mut target,
            &mut references,
            &mut usages,
            &mut variables,
        );
    }
    for (index, section) in sections.iter_mut().enumerate() {
        if holds_text(section.kind, section.name.slice(text)) {
            continue;
        }

        let line = section.header.line;
        let mut target =
            ChunkTarget::new(Some(index), line, &mut section.lines, &mut section.issues);
        analyse(
            text,
            doc.section_chunk(index),
            &mut target,
            &mut references,
            &mut usages,
            &mut variables,
        );
    }

    IniFile {
        path,
        text: text.to_string(),
        encoding,
        namespace,
        preamble,
        preamble_issues,
        sections,
        comments: scan.comments.clone(),
        references,
        usages,
        variables,
        line_index: doc.line_index().clone(),
    }
}

/// Analyses the chunks that `lower_ini` will read, so it has nothing left to parse;
/// gives up when `keep_going` says no.
pub fn analyse_while(
    document: &Document,
    lookup: &Lookup,
    keep_going: &dyn Fn() -> bool,
) -> Result<(), Cancelled> {
    let text = document.text();
    let sections = document.scan().sections.iter().enumerate();
    let read = sections.filter(|(_, section)| {
        let name = section.name.slice(text);
        let (_, kind) = section_kinds(name, lookup);
        !holds_text(kind, name)
    });

    let chunks = read.map(|(index, _)| document.section_chunk(index));
    for chunk in document.preamble_chunk().into_iter().chain(chunks) {
        let analysis = analyse_chunk(chunk, chunk.span.slice(text), keep_going)?;
        chunk.analysis.get_or_init(|| analysis);
    }
    Ok(())
}

/// What lowering fills in for one chunk: the lines it annotates and the issues it collects.
pub(super) struct ChunkTarget<'a> {
    pub section: Option<usize>,
    /// File line the chunk starts on.
    pub line: u32,
    pub lines: &'a mut [LineModel],
    pub issues: &'a mut Vec<Issue>,
}

impl<'a> ChunkTarget<'a> {
    fn new(
        section: Option<usize>,
        line: u32,
        lines: &'a mut [LineModel],
        issues: &'a mut Vec<Issue>,
    ) -> Self {
        Self {
            section,
            line,
            lines,
            issues,
        }
    }

    /// The model of a chunk-local row; comment lines and blank ones have none.
    fn line_at(&mut self, row: u32) -> Option<&mut LineModel> {
        let line = self.line + row;
        let index = self
            .lines
            .binary_search_by_key(&line, |l| l.scanned.line)
            .ok()?;
        Some(&mut self.lines[index])
    }
}

/// ParseIniPreamble: `namespace = ...` renames the file's namespace.
fn declared_namespace(text: &str, preamble: &[LineModel]) -> Option<String> {
    preamble.iter().find_map(|line| {
        let key = line.scanned.key?.slice(text).to_lowercase();
        let value = line.scanned.value?;
        (key == "namespace").then(|| value.slice(text).to_string())
    })
}

fn section_models(
    text: &str,
    scan: &ScannedIni,
    namespace: &str,
    lookup: &Lookup,
) -> Vec<SectionModel> {
    scan.sections
        .iter()
        .map(|scanned| {
            let name = scanned.name.slice(text);
            let (spec, kind) = section_kinds(name, lookup);
            let is_command_list = spec.is_some_and(|s| s.kind == SectionKind::CommandList);
            let lines = if holds_text(kind, name) {
                Vec::new()
            } else {
                line_models(text, &scanned.lines, is_command_list)
            };

            let last_line = scanned.lines.last().unwrap_or(&scanned.header);

            SectionModel {
                name: scanned.name,
                header: scanned.header.clone(),
                chunk: scanned.chunk,
                spec,
                kind,
                qualified_name: qualified_name(name, namespace, lookup),
                lines,
                content_end: last_line.content.end,
                issues: Vec::new(),
            }
        })
        .collect()
}

/// The spec entry and the symbol kind of a section.
/// `analyse_while` has to skip the same sections as `lower_ini`:
/// a chunk that only the latter reads is parsed where nothing can cancel it.
fn section_kinds(
    name: &str,
    lookup: &Lookup,
) -> (Option<&'static SpecSection>, Option<SymbolKind>) {
    let spec = lookup.section_kind(name);
    (spec, spec.and_then(|s| lookup.symbol_kind(s)))
}

/// Whether the lines are the text of a pattern, a replacement or declarations.
fn holds_text(kind: Option<SymbolKind>, name: &str) -> bool {
    shader_regex_part(kind, name).is_some()
}

/// The part after the first `.` in the name of a `[ShaderRegex…]`:
/// `ParseShaderRegexSections` runs a section only without one.
pub fn shader_regex_part(kind: Option<SymbolKind>, name: &str) -> Option<&str> {
    if kind != Some(SymbolKind::ShaderRegex) {
        return None;
    }

    // A namespace can have a `.` too.
    let local = name.rsplit('\\').next().unwrap_or(name);
    let (_, part) = local.split_once('.')?;
    (!part.is_empty()).then_some(part)
}

/// `Prefix\namespace\Local` for a prefixed section in a namespaced file, else the name as written.
fn qualified_name(name: &str, namespace: &str, lookup: &Lookup) -> String {
    match lookup.section_prefix(name) {
        Some(prefix) if !namespace.is_empty() => {
            let local = name.get(prefix.len()..).unwrap_or_default();
            format!("{prefix}\\{namespace}\\{local}")
        }
        _ => name.to_string(),
    }
}

fn line_models(text: &str, lines: &[ScannedLine], is_command_list: bool) -> Vec<LineModel> {
    lines
        .iter()
        .map(|line| LineModel {
            scanned: line.clone(),
            command: line
                .key
                .map(|key| command_of(key.slice(text), is_command_list)),
            statement: None,
            comment: None,
        })
        .collect()
}

/// What the DLL dispatches on: the lower-cased key, minus the `pre `/`post ` list selector
/// of a command-list line (ParseCommandList).
fn command_of(key: &str, is_command_list: bool) -> String {
    let lower = key.to_lowercase();
    if !is_command_list {
        return lower;
    }

    for modifier in ["pre", "post"] {
        if let Some(rest) = lower.strip_prefix(modifier)
            && rest.starts_with(char::is_whitespace)
        {
            return rest.trim_start().to_string();
        }
    }
    lower
}

/// Places one chunk's analysis (read from its tree the first time) in the file: syntax issues,
/// statements, references and declarations, shifted to file offsets and rows.
fn analyse(
    text: &str,
    chunk: &Chunk,
    target: &mut ChunkTarget,
    references: &mut Vec<Reference>,
    usages: &mut Vec<Usage>,
    variables: &mut Vec<VariableDeclaration>,
) {
    let analysis = chunk.analysis.get_or_init(|| {
        run_to_end(|keep_going| analyse_chunk(chunk, chunk.span.slice(text), keep_going))
    });

    for issue in &analysis.issues {
        let placed = place_issue(issue, chunk.span, target.line);
        target.issues.push(placed);
    }
    for (row, kind) in &analysis.statements {
        if let Some(line) = target.line_at(*row)
            && line.statement.is_none()
        {
            line.statement = Some(kind.clone());
        }
    }
    for (row, offset) in &analysis.comments {
        if let Some(line) = target.line_at(*row) {
            line.comment = Some(chunk.span.start + offset);
        }
    }
    references.extend(analysis.references.iter().map(|r| Reference {
        kind: r.kind,
        text: r.text.clone(),
        span: shift(r.span, chunk.span),
        section: target.section,
        access: r.access,
    }));
    usages.extend(analysis.usages.iter().map(|u| Usage {
        kind: u.kind,
        text: u.text.clone(),
        span: shift(u.span, chunk.span),
        section: target.section,
    }));
    variables.extend(analysis.variables.iter().map(|v| VariableDeclaration {
        name: v.name.clone(),
        span: shift(v.span, chunk.span),
        section: target.section,
        scope: v.scope,
        persist: v.persist,
        locked: v.locked,
    }));
}

/// A chunk's syntax issue in file offsets; `first_line` is the file line the chunk starts on.
fn place_issue(issue: &SyntaxIssue, chunk: Span, first_line: u32) -> Issue {
    Issue {
        span: shift(issue.span, chunk),
        line: first_line + issue.row as u32,
        message: issue.message.clone(),
    }
}

fn shift(span: Span, chunk: Span) -> Span {
    Span {
        start: span.start + chunk.start,
        end: span.end + chunk.start,
    }
}
