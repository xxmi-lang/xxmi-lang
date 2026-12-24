//! Syntax issues around a stray `else` or `endif`, which XM106 already reports.

use super::keywords::{FlowKeyword, flow_keyword};
use super::{Finding, RuleContext};
use crate::model::{Issue, SectionModel, place_issue};
use crate::parse::{collect_syntax_issues, new_parser};
use crate::scan::Span;

/// The section's syntax issues as they are without its stray `else` and `endif` lines;
/// `imbalances` are XM106's findings.
///
/// The parser's error at a stray line can run on over the lines after it, valid or not.
/// Dropping or cutting that error could hide a real one, so the section is parsed again.
pub(super) fn issues_without_stray_flow(
    context: &RuleContext,
    section: &SectionModel,
    imbalances: &[Finding],
) -> Vec<Issue> {
    if section.issues.is_empty() {
        return Vec::new();
    }

    let stray = stray_lines(context, section, imbalances);
    if stray.is_empty() {
        return section.issues.clone();
    }

    let chunk = blank_out(section.chunk, &stray, context.text);
    let tree = new_parser()
        .parse(&chunk, None)
        .expect("the parser has a language and no timeout");

    collect_syntax_issues(&tree, &chunk)
        .iter()
        .map(|issue| place_issue(issue, section.chunk, section.header.line))
        .collect()
}

/// A stray `elif` stays in: its condition can have an error of its own.
fn stray_lines(context: &RuleContext, section: &SectionModel, imbalances: &[Finding]) -> Vec<Span> {
    section
        .lines
        .iter()
        .filter(|line| {
            matches!(
                flow_keyword(line, context.text),
                Some(FlowKeyword::Else | FlowKeyword::Endif)
            )
        })
        .map(|line| line.scanned.content)
        .filter(|content| imbalances.iter().any(|found| found.span == *content))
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
