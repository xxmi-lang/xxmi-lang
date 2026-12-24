//! XM106: `if`/`elif`/`else`/`endif` that don't pair up in a command list.

use super::keywords::{FlowKeyword, flow_keyword, written_keyword};
use super::{Finding, FixSpec, RuleContext, insert_line_after};
use crate::model::{LineModel, SectionModel};
use crate::scan::Span;
use crate::spec::SectionKind;

struct OpenIf {
    content: Span,
    saw_else: bool,
}

pub fn check(context: &RuleContext) -> Vec<Finding> {
    let mut findings = Vec::new();
    for section in &context.file.sections {
        if section.spec.map(|s| s.kind) != Some(SectionKind::CommandList) {
            continue;
        }

        let mut open: Vec<OpenIf> = Vec::new();
        for line in &section.lines {
            let keyword = flow_keyword(line, context.text)
                .or_else(|| if_without_condition(line, context.text));
            let Some(keyword) = keyword else {
                continue;
            };
            let content = line.scanned.content;
            let text = content.slice(context.text);

            match (keyword, open.last_mut()) {
                (FlowKeyword::If, _) => open.push(OpenIf {
                    content,
                    saw_else: false,
                }),
                (FlowKeyword::Endif, Some(_)) => {
                    open.pop();
                }
                (FlowKeyword::Endif, None) => findings.push(Finding::new(
                    content,
                    "`endif` without a matching `if`".to_string(),
                )),
                (_, None) => {
                    let written = written_keyword(keyword, text);
                    findings.push(Finding::new(
                        content,
                        format!("`{written}` without a matching `if`"),
                    ));
                }
                (_, Some(top)) if top.saw_else => findings.push(Finding::new(
                    content,
                    format!(
                        "`{}` after `else` in the same `if` block",
                        written_keyword(keyword, text)
                    ),
                )),
                (FlowKeyword::Else, Some(top)) => top.saw_else = true,
                (_, Some(_)) => {}
            }
        }

        let name = context.file.slice(section.name);
        for unclosed in open {
            findings.push(Finding {
                span: unclosed.content,
                message: format!("Scope unbalanced: `if` without `endif` in [{name}]"),
                fix: Some(insert_endif(context.text, section, unclosed.content)),
                severity: None,
            });
        }
    }
    findings
}

/// XM108 reports the `if`; its `endif` isn't a second mistake.
fn if_without_condition(line: &LineModel, text: &str) -> Option<FlowKeyword> {
    let content = line.scanned.content.slice(text);
    content
        .eq_ignore_ascii_case("if")
        .then_some(FlowKeyword::If)
}

/// Adds `endif` after the section's last command, indented like the `if` it closes.
fn insert_endif(text: &str, section: &SectionModel, opening: Span) -> FixSpec {
    let end = section
        .lines
        .last()
        .map_or(opening.end, |line| line.scanned.content.end);
    let (span, new_text) = insert_line_after(text, end, opening.start, "endif");

    FixSpec {
        title: "Add the missing `endif`".to_string(),
        span,
        new_text,
        also: Vec::new(),
    }
}
