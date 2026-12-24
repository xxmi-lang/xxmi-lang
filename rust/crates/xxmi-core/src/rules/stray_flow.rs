//! Syntax issues around a stray `elif`, `else` or `endif`, which XM106 already reports.

use super::keywords::{ELIF_FORMS, FlowKeyword, flow_keyword};
use super::{Finding, RuleContext};
use crate::model::{Issue, LineModel, SectionModel};
use crate::parse::new_parser;
use crate::scan::Span;

/// The section's lines that XM106 reports as stray; `imbalances` are its findings.
pub(super) fn stray_lines<'a>(
    context: &RuleContext,
    section: &'a SectionModel,
    imbalances: &[Finding],
) -> Vec<&'a LineModel> {
    section
        .lines
        .iter()
        .filter(|line| {
            matches!(
                flow_keyword(line, context.text),
                Some(FlowKeyword::Elif | FlowKeyword::Else | FlowKeyword::Endif)
            )
        })
        .filter(|line| {
            let content = line.scanned.content;
            imbalances.iter().any(|found| found.span == content)
        })
        .collect()
}

/// Conditions of stray `elif` lines that can't be read.
/// `ParseElseIfCommand` reads the condition before it looks for the `if`,
/// so such a line has two errors.
pub(super) fn condition_issues(context: &RuleContext, stray: &[&LineModel]) -> Vec<Issue> {
    stray
        .iter()
        .filter_map(|line| Some((line, elif_condition(line, context.text)?)))
        .filter(|(_, condition)| !is_condition(condition.slice(context.text)))
        .map(|(line, condition)| Issue {
            span: condition,
            line: line.scanned.line,
            message: format!(
                "Syntax error: unexpected `{}`",
                condition.slice(context.text)
            ),
        })
        .collect()
}

fn elif_condition(line: &LineModel, text: &str) -> Option<Span> {
    let content = line.scanned.content;
    let written = content.slice(text);
    let keyword = ELIF_FORMS.iter().find(|keyword| {
        written
            .get(..keyword.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(keyword))
    })?;
    let condition = written[keyword.len()..].trim_start();

    Some(Span {
        start: content.end - condition.len(),
        end: content.end,
    })
}

/// Whether the grammar reads the text after an `if`.
fn is_condition(text: &str) -> bool {
    let probe = format!("[CommandListProbe]\nif {text}\nendif\n");
    let tree = new_parser()
        .parse(&probe, None)
        .expect("the parser has a language and no timeout");
    !tree.root_node().has_error()
}
