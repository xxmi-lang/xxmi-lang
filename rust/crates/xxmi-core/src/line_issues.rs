//! Syntax issues by the line that causes them.
//!
//! The parser's error at a line can run on over the lines after it, or show up only on the next one.
//! The DLL reads each line on its own, so a chunk with an error is parsed again line by line.

use tree_sitter::{Parser, Tree};

use crate::parse::{SyntaxIssue, collect_syntax_issues, new_parser, quote_snippet};
use crate::scan::Span;

/// A line's row and code in a chunk, without blanks around the code.
struct CodeLine<'a> {
    row: usize,
    start: usize,
    code: &'a str,
}

/// The issues of the lines that can't be read on their own, in document order.
pub fn line_issues(tree: &Tree, source: &str) -> Vec<SyntaxIssue> {
    let tree_issues = collect_syntax_issues(tree, source);
    if tree_issues.is_empty() {
        return tree_issues;
    }

    let mut parser = new_parser();
    let mut header = String::new();
    let mut found = Vec::new();
    let mut follows_faulty = false;

    for line in code_lines(source) {
        let (open, close) = block_around(line.code);
        let before = format!("{header}{open}");
        let own = issues_between(&mut parser, &before, line.code, close);
        let is_faulty = !own.is_empty();

        if line.code.starts_with('[') {
            // No line can be read below a header that the grammar doesn't know.
            if is_faulty {
                return tree_issues;
            }
            header = format!("{}\n", line.code);
        }

        if is_faulty {
            // The tree shows a smaller part of the line, unless the lines before it got in the way.
            let is_clear = open.is_empty() && !follows_faulty;
            let precise = is_clear.then(|| issues_within(&tree_issues, &line));
            found.extend(precise.flatten().unwrap_or_else(|| line.place(own)));
        }
        follows_faulty = is_faulty;
    }
    found
}

/// The issues of `code` when it is parsed between `before` and `after`; offsets are local to `code`.
pub fn issues_between(
    parser: &mut Parser,
    before: &str,
    code: &str,
    after: &str,
) -> Vec<SyntaxIssue> {
    let text = format!("{before}{code}{after}");
    let tree = parser
        .parse(&text, None)
        .expect("the parser has a language and no timeout");

    let (start, end) = (before.len(), before.len() + code.len());
    let mut issues = collect_syntax_issues(&tree, &text);
    issues.retain(|issue| issue.span.end > start || issue.span.start >= start);

    if issues
        .iter()
        .any(|issue| issue.span.start < start || issue.span.end > end)
    {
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

impl CodeLine<'_> {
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
    let on_line: Vec<SyntaxIssue> = issues
        .iter()
        .filter(|issue| issue.row == line.row)
        .cloned()
        .collect();

    let fits = !on_line.is_empty() && on_line.iter().all(|issue| issue.span.end <= end);
    fits.then_some(on_line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(source: &str) -> Vec<(usize, String)> {
        let tree = new_parser().parse(source, None).expect("parses");
        line_issues(&tree, source)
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
    fn issues_between_are_local_to_the_code() {
        let issues = issues_between(&mut new_parser(), "[CommandListA]\n$a = ", "1 +", "\n");

        let spans: Vec<(usize, usize)> =
            issues.iter().map(|i| (i.span.start, i.span.end)).collect();
        assert_eq!(spans, [(0, 3)]);
    }
}
