//! The tree-sitter parser for the grammar and the syntax issues behind XM001:
//! ERROR and MISSING nodes, and flag lists the grammar accepts but the DLL rejects.

use tree_sitter::{Node, Parser, Tree};

use crate::scan::Span;

/// First non-blank line of a snippet is quoted up to this many UTF-16 code units.
const SNIPPET_LENGTH: usize = 60;

/// The settings whose flags may carry a `+` or `-` sign: the ones parse_masked_flags_field reads
/// (IniHandler.cpp:parse_texture_override_fuzzy_match).
const MASKED_FLAG_KEYS: [&str; 3] = [
    "match_bind_flags",
    "match_cpu_access_flags",
    "match_misc_flags",
];

/// Nodes a flag can be: an item of a list, or the whole value.
const FLAG_KINDS: [&str; 2] = ["fixed_value", "fixed_setting_key_value"];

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
    if node.is_missing() || is_blank_setting_item(node) {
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

/// Flags the grammar accepts but the DLL rejects: signed ones outside MASKED_FLAG_KEYS,
/// and ones with nothing between them (`+write-read`), since the DLL splits a list only at spaces.
pub fn collect_flag_issues(statement: Node, source: &str) -> Vec<SyntaxIssue> {
    let Some((key, value)) = parsed_setting(statement, source) else {
        return Vec::new();
    };
    let takes_signs = MASKED_FLAG_KEYS.iter().any(|k| key.eq_ignore_ascii_case(k));

    let mut cursor = value.walk();
    let flags: Vec<Node> = value
        .named_children(&mut cursor)
        .filter(|child| FLAG_KINDS.contains(&child.kind()))
        .collect();

    flags
        .chunk_by(|left, right| left.end_byte() == right.start_byte())
        .filter_map(|glued| flag_issue(glued, takes_signs, source))
        .collect()
}

/// The key and value of a setting that parsed cleanly.
fn parsed_setting<'a>(statement: Node<'a>, source: &'a str) -> Option<(&'a str, Node<'a>)> {
    if statement.kind() != "setting_statement" || statement.has_error() {
        return None;
    }

    let key = statement.child_by_field_name("key")?;
    let value = statement.child_by_field_name("value")?;
    Some((key.utf8_text(source.as_bytes()).ok()?, value))
}

/// The issue with one or more flags that have nothing between them, if the DLL rejects them.
fn flag_issue(glued: &[Node], takes_signs: bool, source: &str) -> Option<SyntaxIssue> {
    let (first, last) = (glued.first()?, glued.last()?);
    let span = Span {
        start: first.start_byte(),
        end: last.end_byte(),
    };
    let text = span.slice(source);
    let quoted = quote_snippet(text);

    let message = if !takes_signs && text.contains(['+', '-']) {
        format!("Unexpected sign in {quoted}: only `match_*_flags` settings accept signed flags")
    } else if glued.len() > 1 {
        format!("Invalid flag {quoted}: the DLL separates flags only at spaces")
    } else {
        return None;
    };

    Some(SyntaxIssue {
        span,
        row: first.start_position().row,
        message,
    })
}

/// A blank item in a setting's comma list (`1,2,,3`). The missing token is hidden in the tree,
/// so only an empty `numeric_constant` shows it. Key sections may leave items blank
/// (Override.cpp:KeyOverrideCycleParam).
fn is_blank_setting_item(node: Node) -> bool {
    node.kind() == "numeric_constant"
        && node.byte_range().is_empty()
        && node
            .parent()
            .is_some_and(|parent| parent.kind() == "setting_statement_value")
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

    #[test]
    fn blank_list_items_are_reported_in_settings_only() {
        let found = issues("[TextureOverrideA]\niteration = 1,2,,3\niteration = ,1\n");
        assert_eq!(found, ["Missing numeric_constant"; 2]);

        assert!(issues("[KeyA]\ntransition = ,1\n").is_empty());
    }

    fn rejected_flags(text: &str) -> Vec<String> {
        let tree = new_parser().parse(text, None).expect("parses");
        let section = tree.root_node().named_child(0).expect("a section");
        let body = section.child_by_field_name("body").expect("a body");

        body.named_children(&mut body.walk())
            .flat_map(|statement| collect_flag_issues(statement, text))
            .map(|issue| issue.span.slice(text).to_string())
            .collect()
    }

    #[test]
    fn glued_flags_are_one_issue_per_run() {
        let found = rejected_flags(
            "[TextureOverrideA]\nmatch_misc_flags = shared+tiled-guarded tiled +read-write\n",
        );
        assert_eq!(found, ["shared+tiled-guarded", "+read-write"]);
    }

    #[test]
    fn masked_flag_keys_take_signs_in_any_case() {
        for key in MASKED_FLAG_KEYS {
            let upper = key.to_uppercase();
            let text = format!("[TextureOverrideA]\n{key} = +shared -tiled\n{upper} = -shared\n");
            assert!(rejected_flags(&text).is_empty(), "{key}");
        }
    }

    #[test]
    fn signed_flags_are_rejected_in_other_settings() {
        let found =
            rejected_flags("[ResourceA]\nmisc_flags = shared +tiled\nbind_flags = -decoder\n");
        assert_eq!(found, ["+tiled", "-decoder"]);
    }

    #[test]
    fn signs_outside_flag_lists_are_not_signed_flags() {
        let settings = "[ResourceA]\narray = 1-2\nstride = $a-$b\n";
        assert!(rejected_flags(settings).is_empty());

        let key = "[KeyA]\nkey = ctrl-read\n$a = 1,-2\n";
        assert!(rejected_flags(key).is_empty());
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
