//! Walks one chunk's tree for statements, references and variable declarations.

use tree_sitter::{Node, Tree};

use crate::cancel::Cancelled;
use crate::document::Chunk;
use crate::line_issues::read_lines;
use crate::parse::SyntaxIssue;
use crate::scan::{Span, trim_blanks};
use crate::tree_walk::walk;

use super::hidden_lines::adopt;
use super::types::{Access, Reference, Scope, SymbolKind, Usage, UsageKind, VariableDeclaration};

/// Statements whose `name` field is written, not read.
const ASSIGNMENTS: [&str; 3] = [
    "assignment_statement",
    "key_assignment_statement",
    "preset_assignment_statement",
];

const DECLARATIONS: [&str; 4] = [
    "global_declaration",
    "global_initialisation",
    "local_declaration",
    "local_initialisation",
];

const COMMENTS: [&str; 2] = ["comment", "doc_comment"];

/// Reference nodes whose children can hold more references (pool indices, member arguments).
const REFERENCE_CHILDREN: [&str; 2] = ["index_expression", "arguments"];

/// Nodes whose text is a reference, and the kind they refer to.
fn reference_kind(node_kind: &str) -> Option<SymbolKind> {
    Some(match node_kind {
        "callable_commandlist" => SymbolKind::CommandList,
        "callable_customshader" => SymbolKind::CustomShader,
        "custom_resource" => SymbolKind::Resource,
        "resource_pool" => SymbolKind::Pool,
        "preset_section_identifier" => SymbolKind::Preset,
        "named_variable" => SymbolKind::Variable,
        _ => return None,
    })
}

/// What one chunk's tree says, with spans and rows local to the chunk and no section set. A chunk
/// whose text is unchanged keeps its analysis when an edit moves it elsewhere in the file.
#[derive(Default)]
pub struct ChunkAnalysis {
    pub issues: Vec<SyntaxIssue>,
    /// Chunk-local row and node kind of each statement, in document order.
    pub statements: Vec<(u32, String)>,
    /// Chunk-local row and offset of each comment.
    pub comments: Vec<(u32, usize)>,
    pub references: Vec<Reference>,
    pub usages: Vec<Usage>,
    pub variables: Vec<VariableDeclaration>,
}

pub(super) fn analyse_chunk(
    chunk: &Chunk,
    source: &str,
    keep_going: &dyn Fn() -> bool,
) -> Result<ChunkAnalysis, Cancelled> {
    let reading = read_lines(&chunk.tree, source, keep_going)?;
    let mut analysis = analyse_tree(&chunk.tree, source);

    analysis.issues = reading.issues;
    adopt(&mut analysis, &reading.hidden);
    Ok(analysis)
}

/// What the tree says about `source`, apart from its issues.
pub(super) fn analyse_tree(tree: &Tree, source: &str) -> ChunkAnalysis {
    let mut analysis = ChunkAnalysis::default();
    let mut collector = Collector {
        source,
        analysis: &mut analysis,
    };
    walk(tree.root_node(), |node, ancestors| {
        collector.visit(node, ancestors)
    });
    analysis
}

struct Collector<'a> {
    source: &'a str,
    analysis: &'a mut ChunkAnalysis,
}

impl Collector<'_> {
    /// Records what the node says, and tells whether to go on into its children.
    fn visit(&mut self, node: Node, ancestors: &[Node]) -> bool {
        // Text inside an ERROR is reported as XM001, not interpreted.
        if node.is_error() || !node.is_named() || !ancestors.last().is_none_or(|p| reads(*p, node))
        {
            return false;
        }
        self.record_statement(node);
        self.record_comment(node);
        self.record_usage(node);

        if DECLARATIONS.contains(&node.kind()) {
            self.record_declaration(node);
        } else if let Some(kind) = reference_kind(node.kind()) {
            self.record_reference(node, ancestors, kind);
        }
        true
    }

    fn record_statement(&mut self, node: Node) {
        let kind = node.kind();
        if !is_statement(kind) {
            return;
        }

        self.analysis
            .statements
            .push((node.start_position().row as u32, kind.to_string()));
    }

    fn record_comment(&mut self, node: Node) {
        if COMMENTS.contains(&node.kind()) {
            self.analysis
                .comments
                .push((node.start_position().row as u32, node.start_byte()));
        }
    }

    fn record_usage(&mut self, node: Node) {
        let Some((kind, named)) = usage_of(node) else {
            return;
        };
        self.push_usage(kind, named);
    }

    fn push_usage(&mut self, kind: UsageKind, node: Node) {
        self.analysis.usages.push(Usage {
            kind,
            text: self.text_of(node).trim().to_string(),
            span: self.span_of(node),
            section: None,
        });
    }

    fn record_declaration(&mut self, node: Node) {
        let mut cursor = node.walk();
        for keyword in node.children(&mut cursor).filter(|c| is_keyword(*c)) {
            self.push_usage(UsageKind::Modifier, keyword);
        }

        if let Some(variable) = node.child_by_field_name("variable") {
            let has_flag = |flag: &str| node.children(&mut node.walk()).any(|c| c.kind() == flag);
            self.analysis.variables.push(VariableDeclaration {
                name: self.text_of(variable).trim().to_string(),
                span: self.span_of(variable),
                section: None,
                scope: if node.kind().starts_with("local") {
                    Scope::Local
                } else {
                    Scope::Global
                },
                persist: has_flag("persist"),
                locked: has_flag("locked"),
            });
        }
    }

    fn record_reference(&mut self, node: Node, ancestors: &[Node], kind: SymbolKind) {
        let text = self.reference_text(node);
        // After an error the tree can run a pool's name on to the next line.
        if !text.is_empty() && !text.contains('\n') {
            self.analysis.references.push(Reference {
                kind,
                text,
                // A preset's name includes the blanks before it.
                span: trim_blanks(self.source.as_bytes(), self.span_of(node)),
                section: None,
                access: access(node, ancestors),
            });
        }
    }

    /// Reference text as written; a pool's index is not part of its name.
    fn reference_text(&self, node: Node) -> String {
        let mut cursor = node.walk();
        let index = node
            .named_children(&mut cursor)
            .find(|c| c.kind() == "index_expression");
        let end = index.map_or(node.end_byte(), |i| i.start_byte());
        self.source[node.start_byte()..end].trim().to_string()
    }

    fn text_of(&self, node: Node) -> &str {
        &self.source[node.start_byte()..node.end_byte()]
    }

    fn span_of(&self, node: Node) -> Span {
        Span {
            start: node.start_byte(),
            end: node.end_byte(),
        }
    }
}

/// Whether a child of `parent` can hold anything to record.
fn reads(parent: Node, child: Node) -> bool {
    if DECLARATIONS.contains(&parent.kind()) {
        let value = parent
            .child_by_field_name("value")
            .or_else(|| parent.child_by_field_name("expression"));
        return COMMENTS.contains(&child.kind()) || value == Some(child);
    }

    reference_kind(parent.kind()).is_none() || REFERENCE_CHILDREN.contains(&child.kind())
}

/// The node whose text names what `node` uses, for the constructs the spec has entries for.
fn usage_of(node: Node) -> Option<(UsageKind, Node)> {
    let child = |kind: &str| {
        let mut cursor = node.walk();
        node.named_children(&mut cursor).find(|c| c.kind() == kind)
    };
    match node.kind() {
        "builtin_function" => child("function_name").map(|n| (UsageKind::Function, n)),
        "property_access_expression" => {
            let kind = match child("filter") {
                Some(_) => UsageKind::FilterMember,
                None => UsageKind::Member,
            };
            child("resource_property").map(|n| (kind, n))
        }
        "binary_expression" | "unary_expression" => {
            let mut cursor = node.walk();
            let operator = node.children(&mut cursor).find(|c| !c.is_named());
            operator.map(|n| (UsageKind::Operator, n))
        }
        "runtime_parameter" => Some((UsageKind::RuntimeValue, node)),
        "run_instruction_key_value" => Some((UsageKind::RunValue, node)),
        _ => None,
    }
}

/// An unnamed node spelt as a word, such as `global` or `locked` in a declaration.
fn is_keyword(node: Node) -> bool {
    !node.is_named() && node.kind().chars().all(|c| c.is_ascii_alphabetic())
}

fn is_statement(kind: &str) -> bool {
    [
        "_statement",
        "_instruction",
        "_declaration",
        "_initialisation",
    ]
    .iter()
    .any(|suffix| kind.ends_with(suffix))
}

fn access(node: Node, ancestors: &[Node]) -> Access {
    // `$PoolFoo[0] = ...` wraps the pool in a pooled_variable.
    let (target, parent) = match ancestors {
        [.., parent, pooled] if pooled.kind() == "pooled_variable" => (*pooled, *parent),
        [.., parent] => (node, *parent),
        [] => return Access::Read,
    };

    if ASSIGNMENTS.contains(&parent.kind()) && parent.child_by_field_name("name") == Some(target) {
        return Access::Write;
    }
    if parent.kind() == "store_instruction" {
        let mut cursor = parent.walk();
        let written = parent
            .named_children(&mut cursor)
            .find(|c| c.kind() != "instruction");
        if written == Some(target) {
            return Access::Write;
        }
    }
    Access::Read
}
