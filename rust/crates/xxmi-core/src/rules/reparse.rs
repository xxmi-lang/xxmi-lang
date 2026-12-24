//! A section's syntax issues without the lines that a more precise finding reports.

use super::RuleContext;
use crate::model::{Issue, SectionModel, place_issue};
use crate::parse::{collect_syntax_issues, new_parser};
use crate::scan::Span;

/// The section's syntax issues as they are without `lines`.
///
/// The parser's error at such a line can run on over the lines after it, valid or not.
/// Dropping or cutting that error could hide a real one, so the section is parsed again.
pub(super) fn issues_without(
    context: &RuleContext,
    section: &SectionModel,
    lines: &[Span],
) -> Vec<Issue> {
    if section.issues.is_empty() || lines.is_empty() {
        return section.issues.clone();
    }

    let chunk = blank_out(section.chunk, lines, context.text);
    let tree = new_parser()
        .parse(&chunk, None)
        .expect("the parser has a language and no timeout");

    collect_syntax_issues(&tree, &chunk)
        .iter()
        .map(|issue| place_issue(issue, section.chunk, section.header.line))
        .collect()
}

/// The chunk's text with spaces in place of `lines`, so every offset stays the same.
fn blank_out(chunk: Span, lines: &[Span], text: &str) -> String {
    let mut blanked = chunk.slice(text).to_string();
    for line in lines {
        let start = line.start - chunk.start;
        let end = line.end - chunk.start;
        blanked.replace_range(start..end, &" ".repeat(end - start));
    }
    blanked
}
