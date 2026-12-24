//! XM001, XM002 and XM109: what tree-sitter and the decoder could not read. An issue on an
//! expression line is XM109, anywhere else XM001.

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

/// Every syntax issue with the line it sits on, preamble first,
/// minus the lines a dedicated rule names more precisely.
fn issues<'a>(context: &'a RuleContext) -> Vec<(Issue, Option<&'a LineModel>)> {
    let file = context.file;
    let preamble = file
        .preamble_issues
        .iter()
        .map(|issue| (issue.clone(), line_of(&file.preamble, issue)))
        // XM003 owns every preamble line but `namespace` and `condition`, XM111 the flow keywords.
        .filter(|(_, line)| {
            line.is_none_or(|line| outside_section::is_honoured(line, context.text))
        });

    let invalid_names = &enum_value::check(context);
    let sections = file.sections.iter().take_while(|_| (context.keep_going)());
    let sections = sections.flat_map(|section| {
        section_issues(context, section)
            .into_iter()
            .map(move |issue| {
                let line = line_of(&section.lines, &issue);
                (issue, line)
            })
            .filter(move |(issue, line)| !is_claimed(context, section, issue, *line, invalid_names))
    });
    preamble.chain(sections).collect()
}

/// The section's syntax issues, apart from the lines XM108 explains; a rejected list has its own.
fn section_issues(context: &RuleContext, section: &SectionModel) -> Vec<Issue> {
    let lists = key_lists::rejected_lists(context, section);
    let named = key_lists::comma_names(context, section);
    let mut reported: Vec<u32> = lists.iter().map(|list| list.line.scanned.line).collect();
    reported.extend(named.iter().map(|line| line.scanned.line));

    let mut issues = section.issues.clone();
    issues.retain(|issue| {
        !reported.contains(&issue.line) && !arguments::explains(context, issue.line)
    });
    for issue in &mut issues {
        name_empty_group(context, section, issue);
    }
    issues.extend(lists.iter().filter_map(key_lists::RejectedList::issue));
    issues
}

/// Says what an empty `()` does, if the line has no other mistake.
fn name_empty_group(context: &RuleContext, section: &SectionModel, issue: &mut Issue) {
    let Some(line) = line_of(&section.lines, issue) else {
        return;
    };
    let header = section.header.content.slice(context.text);
    let code = line.scanned.content.slice(context.text);

    if empty_group::is_the_issue(code, |filled| {
        reads_cleanly(&mut new_parser(), header, filled)
    }) {
        issue.span = line.scanned.content;
        issue.message = format!("Syntax error: {}", empty_group::PROBLEM);
    }
}

/// Whether XM005, XM006, XM103, XM105, XM110, XM111, XM116 or XM117 reports the line the issue starts on.
fn is_claimed(
    context: &RuleContext,
    section: &SectionModel,
    issue: &Issue,
    line: Option<&LineModel>,
    invalid_names: &[Finding],
) -> bool {
    let Some(line) = line else {
        return issue.line == section.header.line
            && header::is_malformed(section.header.content, context.text);
    };
    // XM110 owns `key =`: it names the cause the syntax error only hints at.
    has_empty_value(Some(line))
        || bare_line::is_malformed(section, line, context.text)
        || is_misplaced_flow(Some(section), line, context.text)
        || !match_flags::line_findings(context, section, line).is_empty()
        || integer_list::line_finding(context, section, line).is_some()
        || invalid_names.iter().any(|found| is_on_line(found, line))
}

pub(super) fn is_on_line(found: &Finding, line: &LineModel) -> bool {
    let content = line.scanned.content;
    (content.start..content.end).contains(&found.span.start)
}

fn line_of<'a>(lines: &'a [LineModel], issue: &Issue) -> Option<&'a LineModel> {
    let found = lines.binary_search_by_key(&issue.line, |line| line.scanned.line);
    found.ok().map(|index| &lines[index])
}

fn has_empty_value(line: Option<&LineModel>) -> bool {
    line.and_then(|line| line.scanned.value)
        .is_some_and(|value| value.start == value.end)
}

pub fn check_parse_errors(context: &RuleContext) -> Vec<Finding> {
    issues(context)
        .into_iter()
        .filter(|(_, line)| !is_expression_line(*line, context.text))
        .map(|(issue, _)| Finding::new(issue.span, issue.message))
        .collect()
}

pub fn check_expressions(context: &RuleContext) -> Vec<Finding> {
    issues(context)
        .into_iter()
        .filter(|(_, line)| is_expression_line(*line, context.text))
        .map(|(issue, _)| {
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
