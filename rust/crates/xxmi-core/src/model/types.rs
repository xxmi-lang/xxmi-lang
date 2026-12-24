//! The typed model of one ini file (docs/01-language-model.md §3).
//! Plain data: no tree-sitter nodes survive lowering.

use std::path::PathBuf;

use line_index::{LineIndex, TextSize, WideEncoding, WideLineCol};
use serde::{Deserialize, Serialize};

use crate::diagnostic::{Position, Range};
use crate::document::offset_at;
use crate::encoding::Encoding;
use crate::scan::{ScannedLine, Span};
use crate::spec::SpecSection;

/// What a reference or a declared section can point at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SymbolKind {
    CommandList,
    CustomShader,
    Resource,
    Pool,
    Preset,
    Key,
    TextureOverride,
    ShaderOverride,
    ShaderRegex,
    Variable,
}

impl SymbolKind {
    /// The symbol a section declares, by the lower-cased name of its DLL table entry.
    pub fn of_section_table(name: &str) -> Option<Self> {
        Some(match name {
            "commandlist" | "builtincommandlist" => Self::CommandList,
            "customshader" | "builtincustomshader" => Self::CustomShader,
            "resource" => Self::Resource,
            "pool" => Self::Pool,
            "preset" => Self::Preset,
            "key" => Self::Key,
            "textureoverride" => Self::TextureOverride,
            "shaderoverride" => Self::ShaderOverride,
            "shaderregex" => Self::ShaderRegex,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::CommandList => "commandlist",
            Self::CustomShader => "customshader",
            Self::Resource => "resource",
            Self::Pool => "pool",
            Self::Preset => "preset",
            Self::Key => "key",
            Self::TextureOverride => "textureoverride",
            Self::ShaderOverride => "shaderoverride",
            Self::ShaderRegex => "shaderregex",
            Self::Variable => "variable",
        }
    }
}

#[derive(Debug)]
pub struct LineModel {
    pub scanned: ScannedLine,
    /// Lower-cased key with any `pre `/`post ` prefix removed (what the DLL dispatches on).
    pub command: Option<String>,
    /// Kind of the first statement node tree-sitter starts on this line.
    pub statement: Option<String>,
    /// Offset of the `;` where the grammar starts a comment behind the code on this line.
    pub comment: Option<usize>,
}

/// A syntax issue with offsets into the whole file.
#[derive(Debug, Clone)]
pub struct Issue {
    pub span: Span,
    /// Zero-based line the issue starts on.
    pub line: u32,
    pub message: String,
}

#[derive(Debug)]
pub struct SectionModel {
    /// The name as written between `[` and `]`.
    pub name: Span,
    pub header: ScannedLine,
    /// From the start of the header's line to the next header.
    pub chunk: Span,
    /// `None` for an unknown prefix (XM101).
    pub spec: Option<&'static SpecSection>,
    /// Symbol kind this section declares.
    pub kind: Option<SymbolKind>,
    /// Name the DLL stores the section under: `Prefix\namespace\Local` for a prefixed section in a
    /// namespaced file, else the name as written. Compare case-insensitively.
    pub qualified_name: String,
    /// Empty for the text sections of a `[ShaderRegex…]`, such as its pattern.
    pub lines: Vec<LineModel>,
    /// Where the content of the last line ends, also one that isn't in `lines`.
    pub content_end: usize,
    pub issues: Vec<Issue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

#[derive(Debug)]
pub struct Reference {
    pub kind: SymbolKind,
    /// As written, e.g. `CommandList\ZZMI\SetTextures`, `ResourceFoo`, `$\TTL\alpha`.
    pub text: String,
    pub span: Span,
    /// Index into `IniFile::sections`, or `None` for the preamble.
    pub section: Option<usize>,
    pub access: Access,
}

/// A construct the spec describes, found by the parser rather than by its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageKind {
    Function,
    Operator,
    /// `->width` and the like.
    Member,
    /// `FilterA->confidence`.
    FilterMember,
    /// A keyword before a variable declaration (`persist`, `locked`).
    Modifier,
    /// `x = frame_number`, `if fps > 30`: a value the DLL reads at run time.
    RuntimeValue,
    /// The right-hand side of a `run =` line that names a built-in command.
    RunValue,
}

#[derive(Debug)]
pub struct Usage {
    pub kind: UsageKind,
    pub text: String,
    pub span: Span,
    /// Index into `IniFile::sections`, or `None` for the preamble.
    pub section: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Global,
    Local,
}

#[derive(Debug)]
pub struct VariableDeclaration {
    /// As written, e.g. `$alpha`.
    pub name: String,
    pub span: Span,
    pub section: Option<usize>,
    pub scope: Scope,
    pub persist: bool,
    pub locked: bool,
}

pub struct IniFile {
    pub path: PathBuf,
    pub text: String,
    pub encoding: Encoding,
    /// Effective namespace: `namespace =` if declared, else the path-derived default ('' for d3dx.ini).
    pub namespace: String,
    pub preamble: Vec<LineModel>,
    pub preamble_issues: Vec<Issue>,
    pub sections: Vec<SectionModel>,
    /// `;` comment lines, for suppression directives.
    pub comments: Vec<ScannedLine>,
    pub references: Vec<Reference>,
    pub usages: Vec<Usage>,
    pub variables: Vec<VariableDeclaration>,
    pub line_index: LineIndex,
}

impl IniFile {
    pub fn slice(&self, span: Span) -> &str {
        span.slice(&self.text)
    }

    /// Byte span to LSP range (zero-based line, UTF-16 column).
    pub fn range_of(&self, span: Span) -> Range {
        Range {
            start: self.position_of(span.start),
            end: self.position_of(span.end),
        }
    }

    /// Byte offset of an LSP position; one past a line's end is that line's end,
    /// and one past the last line is the end of the text.
    pub fn offset_at(&self, pos: Position) -> usize {
        offset_at(&self.text, &self.line_index, pos)
    }

    fn position_of(&self, offset: usize) -> Position {
        let line_col = self.line_index.line_col(TextSize::new(offset as u32));
        // Offsets sit on char boundaries; the byte column is the fallback if one ever doesn't.
        let wide = self
            .line_index
            .to_wide(WideEncoding::Utf16, line_col)
            .unwrap_or(WideLineCol {
                line: line_col.line,
                col: line_col.col,
            });
        Position {
            line: wide.line,
            character: wide.col,
        }
    }
}
