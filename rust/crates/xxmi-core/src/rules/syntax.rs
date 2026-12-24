//! XM001, XM002 and XM109: what tree-sitter and the decoder could not read. An issue on an
//! expression line is XM109, anywhere else XM001.

use std::collections::HashSet;

use super::keywords::{is_expression_line, is_misplaced_flow};
use super::{
    Finding, RuleContext, arguments, bare_line, empty_group, enum_value, header, integer_list,
    key_lists, match_flags, outside_section,
};
use crate::encoding::Encoding;
use crate::line_issues::reads_cleanly;
use crate::model::{Issue, LineModel, SectionModel};
use crate::parse::new_parser;
use crate::scan::Span;

const NON_UTF8: &str = "File isn't valid UTF-8 (likely GBK or Shift-JIS). The DLL reads inis as UTF-8, so non-ASCII text such as names and paths won't read as intended.";

/// The syntax issues that start on one line.
/// A line can have thousands, and the checks read all of it: they run once per line, not per issue.
struct LineIssues<'a> {
    number: u32,
    /// `None` for a section's header.
    line: Option<&'a LineModel>,
    issues: Vec<Issue>,
}

fn by_line<'a>(lines: &'a [LineModel], issues: &[Issue]) -> Vec<LineIssues<'a>> {
    issues
        .chunk_by(|a, b| a.line == b.line)
        .map(|on_line| LineIssues {
            number: on_line[0].line,
            line: line_at(lines, on_line[0].line),
            issues: on_line.to_vec(),
        })
        .collect()
}

/// Every line with syntax issues, preamble first,
/// minus the lines a dedicated rule names more precisely.
fn issues<'a>(context: &'a RuleContext) -> Vec<LineIssues<'a>> {
    let file = context.file;
    let preamble = by_line(&file.preamble, &file.preamble_issues)
        .into_iter()
        // XM003 owns every preamble line but `namespace` and `condition`, XM111 the flow keywords.
        .filter(|found| {
            found
                .line
                .is_none_or(|line| outside_section::is_honoured(line, context.text))
        });

    let invalid_names = &enum_value::check(context);
    let sections = file.sections.iter().take_while(|_| (context.keep_going)());
    let sections = sections.flat_map(|section| {
        section_issues(context, section)
            .into_iter()
            .take_while(|_| (context.keep_going)())
            .filter(move |found| !is_claimed(context, section, found, invalid_names))
    });
    preamble.chain(sections).collect()
}

/// The section's syntax issues, apart from the lines XM108 explains; a rejected list has its own.
fn section_issues<'a>(context: &RuleContext, section: &'a SectionModel) -> Vec<LineIssues<'a>> {
    let lists = key_lists::rejected_lists(context, section);
    let named = key_lists::comma_names(context, section);
    let mut reported: HashSet<u32> = lists.iter().map(|list| list.line.scanned.line).collect();
    reported.extend(named.iter().map(|line| line.scanned.line));

    let mut issues = section.issues.clone();
    issues.retain(|issue| {
        !reported.contains(&issue.line) && !arguments::explains(context, issue.line)
    });

    let mut found = by_line(&section.lines, &issues);
    for on_line in &mut found {
        if !(context.keep_going)() {
            return found;
        }
        name_empty_group(context, section, on_line);
    }

    let list_issues = lists.iter().filter_map(key_lists::RejectedList::issue);
    found.extend(by_line(&section.lines, &list_issues.collect::<Vec<_>>()));
    found
}

/// Says what an empty `()` does, if the line has no other mistake.
/// A cancelled parse counts as another mistake: what the rule finds is dropped then.
fn name_empty_group(context: &RuleContext, section: &SectionModel, found: &mut LineIssues) {
    let Some(line) = found.line else {
        return;
    };
    let header = section.header.content.slice(context.text);
    let code = line.scanned.content.slice(context.text);

    if empty_group::is_the_issue(code, |filled| {
        reads_cleanly(&mut new_parser(), header, filled, context.keep_going).unwrap_or(false)
    }) {
        for issue in &mut found.issues {
            issue.span = line.scanned.content;
            issue.message = format!("Syntax error: {}", empty_group::PROBLEM);
        }
    }
}

/// Whether XM005, XM006, XM103, XM105, XM110, XM111, XM116 or XM117 reports the line.
fn is_claimed(
    context: &RuleContext,
    section: &SectionModel,
    found: &LineIssues,
    invalid_names: &[Finding],
) -> bool {
    let Some(line) = found.line else {
        return found.number == section.header.line
            && header::is_malformed(section.header.content, context.text);
    };
    // XM110 owns `key =`: it names the cause the syntax error only hints at.
    has_empty_value(Some(line))
        || bare_line::is_malformed(section, line, context.text)
        || is_misplaced_flow(Some(section), line, context.text)
        || !match_flags::line_findings(context, section, line).is_empty()
        || integer_list::line_finding(context, section, line).is_some()
        || has_finding(invalid_names, line)
}

/// Whether one of the findings, which are in document order, starts on the line.
fn has_finding(findings: &[Finding], line: &LineModel) -> bool {
    let start = line.scanned.content.start;
    let next = findings.partition_point(|found| found.span.start < start);
    findings
        .get(next)
        .is_some_and(|found| is_on_line(found, line))
}

pub(super) fn is_on_line(found: &Finding, line: &LineModel) -> bool {
    let content = line.scanned.content;
    (content.start..content.end).contains(&found.span.start)
}

fn line_at(lines: &[LineModel], number: u32) -> Option<&LineModel> {
    let found = lines.binary_search_by_key(&number, |line| line.scanned.line);
    found.ok().map(|index| &lines[index])
}

fn has_empty_value(line: Option<&LineModel>) -> bool {
    line.and_then(|line| line.scanned.value)
        .is_some_and(|value| value.start == value.end)
}

pub fn check_parse_errors(context: &RuleContext) -> Vec<Finding> {
    issues(context)
        .into_iter()
        .filter(|found| !is_expression_line(found.line, context.text))
        .flat_map(|found| found.issues)
        .map(|issue| Finding::new(issue.span, issue.message))
        .collect()
}

pub fn check_expressions(context: &RuleContext) -> Vec<Finding> {
    issues(context)
        .into_iter()
        .filter(|found| is_expression_line(found.line, context.text))
        .flat_map(|found| found.issues)
        .map(|issue| {
            let detail = issue.message.strip_prefix("Syntax error: ");
            Finding::new(
                issue.span,
                format!("Malformed expression: {}", detail.unwrap_or(&issue.message)),
            )
        })
        .collect()
}

pub fn check_encoding(context: &RuleContext) -> Vec<Finding> {
    if context.file.encoding != Encoding::Unknown {
        return Vec::new();
    }
    vec![Finding::new(
        Span { start: 0, end: 0 },
        NON_UTF8.to_string(),
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_issues_of_a_line_are_checked_at_once() {
        let issue = |line| Issue {
            span: Span { start: 0, end: 0 },
            line,
            message: String::new(),
        };
        let issues = [vec![issue(1); 1000], vec![issue(2)]].concat();

        let found: Vec<(u32, usize)> = by_line(&[], &issues)
            .iter()
            .map(|on_line| (on_line.number, on_line.issues.len()))
            .collect();
        assert_eq!(found, [(1, 1000), (2, 1)]);
    }
}
