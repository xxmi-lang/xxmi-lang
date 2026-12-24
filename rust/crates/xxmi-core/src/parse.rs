//! The tree-sitter parser for the grammar and the ERROR/MISSING collection behind XM001.

use std::ops::ControlFlow;

use tree_sitter::{Node, ParseOptions, ParseState, Parser, Point, Tree};

use crate::cancel::Cancelled;
use crate::scan::Span;
use crate::tree_walk::walk;

/// First non-blank line of a snippet is quoted up to this many UTF-16 code units.
const SNIPPET_LENGTH: usize = 60;

pub fn new_parser() -> Parser {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_migoto::LANGUAGE.into())
        .expect("the vendored grammar matches the tree-sitter runtime");
    parser
}

/// Parses `text` with a parser from `new_parser`, unless `keep_going` says no.
/// It is asked before the parse and all through it: some malformed text takes minutes.
pub fn parse_while(
    parser: &mut Parser,
    text: &str,
    keep_going: &dyn Fn() -> bool,
) -> Result<Tree, Cancelled> {
    if !keep_going() {
        return Err(Cancelled);
    }

    let mut read = |offset: usize, _: Point| text.as_bytes().get(offset..).unwrap_or_default();
    let mut check = |_: &ParseState| {
        if keep_going() {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(())
        }
    };
    let options = ParseOptions::new().progress_callback(&mut check);

    let tree = parser.parse_with_options(&mut read, None, Some(options));
    tree.ok_or_else(|| {
        // Without a reset, the next parse would go on with this text.
        parser.reset();
        Cancelled
    })
}

/// A node the grammar could not fit into the tree, with offsets local to the parsed text.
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
    walk(root, |node, ancestors| {
        if !node.has_error() && !node.is_missing() {
            return false;
        }

        let found = issue_at(node, ancestors.last(), source);
        let goes_on = found.is_none();
        issues.extend(found);
        goes_on
    });
    issues
}

/// The issue that the node itself is, if it is one.
fn issue_at(node: Node, parent: Option<&Node>, source: &str) -> Option<SyntaxIssue> {
    if node.is_missing() {
        return Some(issue(node, format!("Missing {}", describe_missing(node))));
    }
    if node.is_error() {
        let text = node.utf8_text(source.as_bytes()).unwrap_or_default();
        let mut found = issue(
            node,
            format!("Syntax error: unexpected {}", quote_snippet(text)),
        );
        // The grammar's error token takes the line break, but the next line is not part of the error.
        found.span.end = found.span.start + text.trim_end_matches(['\r', '\n']).len();
        return Some(found);
    }

    // The tree hides the missing token of an operand that isn't there (`$a = ()`).
    // Between the parentheses of a call it can be right (`ResourceA->size()`): XM108 checks that.
    let is_argument = parent.is_some_and(|p| p.kind() == "arguments");
    let is_hidden = node.child_count() == 0 && !is_argument;
    is_hidden.then(|| issue(node, "Missing value".to_string()))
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
pub(crate) fn quote_snippet(text: &str) -> String {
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
    use std::cell::Cell;

    use super::*;

    fn issues(text: &str) -> Vec<String> {
        let tree = new_parser().parse(text, None).expect("parses");
        collect_syntax_issues(&tree, text)
            .into_iter()
            .map(|i| i.message)
            .collect()
    }

    #[test]
    fn a_cancelled_parse_ends_early_and_leaves_the_parser_as_new() {
        let slow = format!("[A]\nmatch_bind_flags = {}\n", "+foo ".repeat(500));
        let mut parser = new_parser();

        let asked = Cell::new(0);
        let mut parse_until = |limit: usize| {
            asked.set(0);
            let tree = parse_while(&mut parser, &slow, &|| {
                asked.set(asked.get() + 1);
                asked.get() <= limit
            });
            (tree.is_ok(), asked.get())
        };

        let (is_parsed, total) = parse_until(usize::MAX);
        assert!(is_parsed);
        assert!(total > 10);

        let limit = total / 2;
        assert_eq!(parse_until(limit), (false, limit + 1));

        let next = "[Constants]\nglobal $a = 1\n";
        let tree = parse_while(&mut parser, next, &|| true).unwrap();
        let expected = new_parser().parse(next, None).unwrap();
        assert_eq!(tree.root_node().to_sexp(), expected.root_node().to_sexp());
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

    #[test]
    fn long_snippets_are_shortened() {
        let line = "x".repeat(80);
        assert_eq!(
            quote_snippet(&line),
            format!("`{}…`", "x".repeat(SNIPPET_LENGTH))
        );
    }
}
