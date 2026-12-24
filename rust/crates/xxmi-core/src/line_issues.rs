//! Syntax issues by the line that causes them.
//!
//! The parser's error at a line can run on over the lines after it, or show up only on the next one.
//! The DLL reads each line on its own, so a chunk with an error is parsed again line by line.

use std::collections::HashSet;

use tree_sitter::{Node, Parser, Tree};

use crate::cancel::Cancelled;
use crate::parse::{SyntaxIssue, collect_syntax_issues, new_parser, parse_while, quote_snippet};
use crate::scan::Span;
use crate::tree_walk::walk;

/// What the lines of a chunk say on their own.
pub struct LineReading {
    /// The issues of the lines that can't be read, in document order.
    pub issues: Vec<SyntaxIssue>,
    /// The lines that can be read, but that an error near them hides in the chunk's tree.
    pub hidden: Vec<HiddenLine>,
}

/// A line without an issue, with a tree of its own.
pub struct HiddenLine {
    /// The row and offset in the chunk of the line's code.
    pub row: usize,
    pub start: usize,
    pub parsed: ParsedCode,
}

/// Code that is parsed with other text around it.
pub struct ParsedCode {
    pub text: String,
    /// Where the code is in `text`.
    pub code: Span,
    pub tree: Tree,
}

/// A line's row and code in a chunk, without blanks around the code.
struct CodeLine<'a> {
    row: usize,
    start: usize,
    code: &'a str,
}

/// Reads the lines of a chunk one by one if its tree has an error or can run two of them together.
pub fn read_lines(
    tree: &Tree,
    source: &str,
    keep_going: &dyn Fn() -> bool,
) -> Result<LineReading, Cancelled> {
    let tree_issues = collect_syntax_issues(tree, source);
    let mut hidden = Vec::new();
    if tree_issues.is_empty() && !has_empty_value(source) {
        return Ok(LineReading {
            issues: tree_issues,
            hidden,
        });
    }

    let read_whole = whole_statements(tree, source);
    let mut parser = new_parser();
    let mut header = String::new();
    let mut found = Vec::new();
    let mut follows_faulty = false;

    for line in code_lines(source) {
        if read_whole.contains(&line.span()) {
            follows_faulty = false;
            continue;
        }

        let (open, close) = block_around(line.code);
        let before = format!("{header}{open}");
        let parsed = parse_between(&mut parser, &before, line.code, close, keep_going)?;
        let own = parsed.issues();
        let is_faulty = !own.is_empty();

        if line.code.starts_with('[') {
            // No line can be read below a header that the grammar doesn't know.
            if is_faulty {
                return Ok(LineReading {
                    issues: tree_issues,
                    hidden: Vec::new(),
                });
            }
            header = format!("{}\n", line.code);
        } else if !is_faulty {
            hidden.push(HiddenLine {
                row: line.row,
                start: line.start,
                parsed,
            });
        }

        if is_faulty {
            // The tree shows a smaller part of the line, unless the lines before it got in the way.
            let is_clear = open.is_empty() && !follows_faulty;
            let precise = is_clear.then(|| issues_within(&tree_issues, &line));
            found.extend(precise.flatten().unwrap_or_else(|| line.place(own)));
        }
        follows_faulty = is_faulty;
    }
    Ok(LineReading {
        issues: found,
        hidden,
    })
}

/// Whether a line ends at its `=`: the grammar can take the next line for the value.
fn has_empty_value(source: &str) -> bool {
    code_lines(source).any(|line| line.code.ends_with('='))
}

/// Whether the grammar reads the line `code` below the header of its section.
pub fn reads_cleanly(
    parser: &mut Parser,
    header: &str,
    code: &str,
    keep_going: &dyn Fn() -> bool,
) -> Result<bool, Cancelled> {
    let (open, close) = block_around(code);
    let before = format!("{header}\n{open}");
    let issues = issues_between(parser, &before, code, close, keep_going)?;
    Ok(issues.is_empty())
}

/// The issues of `code` when it is parsed between `before` and `after`; offsets are local to `code`.
pub fn issues_between(
    parser: &mut Parser,
    before: &str,
    code: &str,
    after: &str,
    keep_going: &dyn Fn() -> bool,
) -> Result<Vec<SyntaxIssue>, Cancelled> {
    let parsed = parse_between(parser, before, code, after, keep_going)?;
    Ok(parsed.issues())
}

fn parse_between(
    parser: &mut Parser,
    before: &str,
    code: &str,
    after: &str,
    keep_going: &dyn Fn() -> bool,
) -> Result<ParsedCode, Cancelled> {
    let text = format!("{before}{code}{after}");
    let tree = parse_while(parser, &text, keep_going)?;

    let code = Span {
        start: before.len(),
        end: before.len() + code.len(),
    };
    Ok(ParsedCode { text, code, tree })
}

impl ParsedCode {
    /// The issues of the code; offsets are local to it.
    fn issues(&self) -> Vec<SyntaxIssue> {
        let Span { start, end } = self.code;
        let mut issues = collect_syntax_issues(&self.tree, &self.text);
        issues.retain(|issue| issue.span.end > start || issue.span.start >= start);

        if issues
            .iter()
            .any(|issue| issue.span.start < start || issue.span.end > end)
        {
            let code = self.code.slice(&self.text);
            return vec![SyntaxIssue {
                span: Span {
                    start: 0,
                    end: code.len(),
                },
                row: 0,
                message: format!("Syntax error: unexpected {}", quote_snippet(code)),
            }];
        }

        for issue in &mut issues {
            issue.span.start -= start;
            issue.span.end -= start;
        }
        issues
    }
}

impl CodeLine<'_> {
    fn span(&self) -> (usize, usize) {
        (self.start, self.start + self.code.len())
    }

    /// Moves issues that are local to the code to their place in the chunk.
    fn place(&self, issues: Vec<SyntaxIssue>) -> Vec<SyntaxIssue> {
        issues
            .into_iter()
            .map(|issue| SyntaxIssue {
                span: Span {
                    start: self.start + issue.span.start,
                    end: self.start + issue.span.end,
                },
                row: self.row,
                message: issue.message,
            })
            .collect()
    }
}

/// Where the tree has a statement, or a line of an `if` block, that is on one line and has no error.
/// A line that is all of it needs no parse of its own.
fn whole_statements(tree: &Tree, source: &str) -> HashSet<(usize, usize)> {
    let root = tree.root_node();
    // The tree can find a header in the middle of a faulty line,
    // and then it reads the lines below as a section that isn't there.
    if has_stray_header(root, source) {
        return HashSet::new();
    }

    let mut found = HashSet::new();
    walk(root, |node, _| {
        let is_one_line = node.start_position().row == node.end_position().row;
        if !is_one_line {
            let condition = node.child_by_field_name("condition");
            found.extend(condition.and_then(|condition| condition_line(node, condition)));
        } else if is_statement(node.kind()) && !node.has_error() {
            found.insert((node.start_byte(), node.end_byte()));
        }
        !is_one_line
    });
    found
}

fn has_stray_header(root: Node, source: &str) -> bool {
    let mut is_found = false;
    walk(root, |node, _| {
        if node.kind().ends_with("_section") {
            let before = source[..node.start_byte()].rsplit('\n').next();
            is_found |= before.is_some_and(|before| !before.trim().is_empty());
            return false;
        }
        // The grammar finds a section below other text only next to an error.
        !is_found && node.has_error()
    });
    is_found
}

/// The `if` or `elif` line that starts a branch, without the block below it.
fn condition_line(branch: Node, condition: Node) -> Option<(usize, usize)> {
    let is_one_line = branch.start_position().row == condition.end_position().row;
    let mut cursor = branch.walk();
    let mut parts = branch
        .children(&mut cursor)
        .take_while(|part| part.start_byte() <= condition.start_byte());

    let is_whole = is_one_line && parts.all(|part| !part.has_error());
    is_whole.then(|| (branch.start_byte(), condition.end_byte()))
}

fn is_statement(kind: &str) -> bool {
    kind.ends_with("_statement") || kind.ends_with("_instruction") || kind == "endif"
}

/// The chunk's lines without the blank ones and comments.
fn code_lines(source: &str) -> impl Iterator<Item = CodeLine<'_>> {
    let mut offset = 0;
    let lines = source.split('\n').enumerate().map(move |(row, line)| {
        let written = line.strip_suffix('\r').unwrap_or(line);
        let code = written.trim_start_matches([' ', '\t']);
        let start = offset + written.len() - code.len();
        offset += line.len() + 1;

        CodeLine {
            row,
            start,
            code: code.trim_end_matches([' ', '\t']),
        }
    });

    lines.filter(|line| !line.code.is_empty() && !line.code.starts_with(';'))
}

/// The rest of an `if` block, before and after a line that is only valid as a part of one.
fn block_around(code: &str) -> (&'static str, &'static str) {
    let word = code
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or_default();

    match word.to_ascii_lowercase().as_str() {
        "if" => ("", "\nendif\n"),
        "elif" | "else" => ("if 1\n", "\nendif\n"),
        "endif" => ("if 1\n", "\n"),
        _ => ("", "\n"),
    }
}

/// The issues that start on the line; `None` if there are none or one runs past its end.
fn issues_within(issues: &[SyntaxIssue], line: &CodeLine) -> Option<Vec<SyntaxIssue>> {
    let end = line.start + line.code.len();
    let first = issues.partition_point(|issue| issue.row < line.row);
    let on_line: Vec<SyntaxIssue> = issues[first..]
        .iter()
        .take_while(|issue| issue.row == line.row)
        .cloned()
        .collect();

    let fits = !on_line.is_empty() && on_line.iter().all(|issue| issue.span.end <= end);
    fits.then_some(on_line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::run_to_end;

    fn found(source: &str) -> Vec<(usize, String)> {
        let tree = new_parser().parse(source, None).expect("parses");
        run_to_end(|keep_going| read_lines(&tree, source, keep_going))
            .issues
            .into_iter()
            .map(|issue| (issue.row, issue.span.slice(source).to_string()))
            .collect()
    }

    #[test]
    fn an_unfinished_line_leaves_the_next_one_alone() {
        assert_eq!(
            found("[CommandListA]\r\n  $a = 2 +\r\n\r\n$a = 1\r\n$a = 3\r\n"),
            [(1, "$a = 2 +".to_string())]
        );
    }

    #[test]
    fn an_open_block_hides_no_line_and_is_no_issue() {
        assert_eq!(
            found("[CommandListA]\nif $a\n$a = 2 +\nelse\n$a = (1\n"),
            [(2, "$a = 2 +".to_string()), (4, "$a = (1".to_string())]
        );
    }

    #[test]
    fn a_header_after_other_text_starts_no_section() {
        let faulty: Vec<usize> = found("x [CommandListA]\nstore = $a, ResourceA, 0\n$a = 1\n")
            .iter()
            .map(|(row, _)| *row)
            .collect();
        assert_eq!(faulty, [0, 1, 2]);
    }

    #[test]
    fn issues_between_are_local_to_the_code() {
        let issues = run_to_end(|keep_going| {
            let parser = &mut new_parser();
            issues_between(parser, "[CommandListA]\n$a = ", "1 +", "\n", keep_going)
        });

        let spans: Vec<(usize, usize)> =
            issues.iter().map(|i| (i.span.start, i.span.end)).collect();
        assert_eq!(spans, [(0, 3)]);
    }
}
