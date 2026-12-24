//! The typed model of an ini file and the lowering that builds it.

mod collect;
mod hidden_lines;
mod lower;
pub mod mesh;
mod types;

pub use collect::ChunkAnalysis;
pub(crate) use lower::shader_regex_part;
pub use lower::{LowerOptions, analyse_while, lower_ini};
pub use types::{
    Access, IniFile, Issue, LineModel, Reference, Scope, SectionModel, SymbolKind, Usage,
    UsageKind, VariableDeclaration,
};
