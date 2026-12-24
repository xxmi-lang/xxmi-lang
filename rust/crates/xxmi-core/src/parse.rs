//! The tree-sitter parser for the grammar and the syntax issues behind XM001:
//! ERROR and MISSING nodes, and glued flags the grammar accepts but the DLL rejects.

use tree_sitter::{Node, Parser, Tree};

use crate::scan::Span;

/// First non-blank line of a snippet is quoted up to this many UTF-16 code units.
const SNIPPET_LENGTH: usize = 60;

pub fn new_parser() -> Parser {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_migoto::LANGUAGE.into())
        .expect("the vendored grammar matches the tree-sitter runtime");
    parser
}

/// Text the grammar or the DLL can't read, with offsets local to the parsed text.
#[derive(Debug, Clone)]
pub struct SyntaxIssue {
    pub span: Span,
    /// Row the issue starts on, local to the parsed text.
    pub row: usize,
    pub message: String,
}

/// The outermost ERROR nodes and all MISSING nodes, in document order.
pub fn collect_syntax_issues(tree: &Tree, source: &str) -> Vec<SyntaxIssue> {
    let mut issues = Vec::new();
    let root = tree.root_node();
    if root.has_error() {
        visit(root, source, &mut issues);
    }
    issues
}

fn visit(node: Node, source: &str, issues: &mut Vec<SyntaxIssue>) {
    if node.is_missing() {
        issues.push(issue(node, format!("Missing {}", describe_missing(node))));
        return;
    }
    if node.is_error() {
        let text = node.utf8_text(source.as_bytes()).unwrap_or_default();
        issues.push(issue(
            node,
            format!("Syntax error: unexpected {}", quote_snippet(text)),
        ));
        return;
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.has_error() || child.is_missing() {
            visit(child, source, issues);
        }
    }
}

/// Flags with no space between them, such as `+write-read`. The grammar reads them as several flags,
/// but the DLL splits only at spaces and rejects them (IniHandler.cpp:parse_masked_flags_field).
pub fn collect_glued_flags(statement: Node, source: &str) -> Vec<SyntaxIssue> {
    let Some(value) = flag_list(statement, source) else {
        return Vec::new();
    };

    let mut cursor = value.walk();
    let flags: Vec<Node> = value
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "fixed_value")
        .collect();

    flags
        .chunk_by(|left, right| left.end_byte() == right.start_byte())
        .filter(|glued| glued.len() > 1)
        .map(|glued| glued_flags_issue(glued, source))
        .collect()
}

/// The value of a flag setting (`bind_flags`, `match_cpu_access_flags`, …) that parsed cleanly.
fn flag_list<'tree>(statement: Node<'tree>, source: &str) -> Option<Node<'tree>> {
    if statement.kind() != "setting_statement" || statement.has_error() {
        return None;
    }

    let key = statement.child_by_field_name("key")?;
    let key = key.utf8_text(source.as_bytes()).ok()?;
    if !key.to_ascii_lowercase().ends_with("flags") {
        return None;
    }
    statement.child_by_field_name("value")
}

fn glued_flags_issue(glued: &[Node], source: &str) -> SyntaxIssue {
    let (first, last) = (glued[0], glued[glued.len() - 1]);
    let span = Span {
        start: first.start_byte(),
        end: last.end_byte(),
    };

    SyntaxIssue {
        span,
        row: first.start_position().row,
        message: format!(
            "Invalid flag {}: the DLL separates flags only at spaces",
            quote_snippet(span.slice(source))
        ),
    }
}

fn issue(node: Node, message: String) -> SyntaxIssue {
    SyntaxIssue {
        span: Span {
            start: node.start_byte(),
            end: node.end_byte(),
        },
        row: node.start_position().row,
        message,
    }
}

fn describe_missing(node: Node) -> String {
    if node.is_named() {
        node.kind().to_string()
    } else {
        format!("\"{}\"", node.kind())
    }
}

/// First non-blank line of `text`, shortened, in backticks.
fn quote_snippet(text: &str) -> String {
    let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty()) else {
        return "end of line".to_string();
    };

    let mut units = 0;
    let mut shortened = String::new();
    for c in line.chars() {
        units += c.len_utf16();
        if units > SNIPPET_LENGTH {
            return format!("`{shortened}…`");
        }
        shortened.push(c);
    }
    format!("`{line}`")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issues(text: &str) -> Vec<String> {
        let tree = new_parser().parse(text, None).expect("parses");
        collect_syntax_issues(&tree, text)
            .into_iter()
            .map(|i| i.message)
            .collect()
    }

    #[test]
    fn clean_text_has_no_issues() {
        assert!(issues("[Constants]\nglobal $a = 1\n").is_empty());
    }

    #[test]
    fn garbage_line_is_quoted() {
        let found = issues("[Constants]\nglobal $ok = 1\nthis line is not valid");
        assert_eq!(found, ["Syntax error: unexpected `this line is not valid`"]);
    }

    fn glued_flags(text: &str) -> Vec<String> {
        let tree = new_parser().parse(text, None).expect("parses");
        let section = tree.root_node().named_child(0).expect("a section");
        let body = section.child_by_field_name("body").expect("a body");

        body.named_children(&mut body.walk())
            .flat_map(|statement| collect_glued_flags(statement, text))
            .map(|issue| issue.span.slice(text).to_string())
            .collect()
    }

    #[test]
    fn glued_flags_are_one_issue_per_run() {
        let found =
            glued_flags("[ResourceA]\nmisc_flags = shared+tiled-guarded tiled +read-write\n");
        assert_eq!(found, ["shared+tiled-guarded", "+read-write"]);
    }

    #[test]
    fn signs_outside_flag_lists_are_not_glued_flags() {
        let settings = "[ResourceA]\nfilename = body-shared\narray = 1-2\nstride = $a-$b\n";
        assert!(glued_flags(settings).is_empty());

        let key = "[KeyA]\nkey = ctrl-read\n$a = 1,-2\n";
        assert!(glued_flags(key).is_empty());
    }

    #[test]
    fn long_snippets_are_shortened() {
        let line = "x".repeat(80);
        assert_eq!(
            quote_snippet(&line),
            format!("`{}…`", "x".repeat(SNIPPET_LENGTH))
        );
    }
}
