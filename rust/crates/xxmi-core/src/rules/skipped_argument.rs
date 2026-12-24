//! Arguments of a draw command that are left blank, for XM108 (`drawindexed = 0,,0`).

use super::argument_count::{arguments, counted_command, is_special};
use super::inline_comment::before_semicolon;
use super::{Finding, RuleContext};
use crate::line_issues::issues_between;
use crate::model::{Issue, LineModel, SectionModel};
use crate::parse::new_parser;
use crate::scan::Span;
use crate::spec::{CommandKind, SectionKind, SpecCommand};

/// A draw or dispatch command with at least one blank argument.
pub(super) struct SkippedArguments<'a> {
    pub line: &'a LineModel,
    command: &'static SpecCommand,
    value: Span,
    arguments: Vec<Span>,
}

/// The section's draw commands with a blank argument.
pub(super) fn skipped_arguments<'a>(
    context: &RuleContext,
    section: &'a SectionModel,
) -> Vec<SkippedArguments<'a>> {
    if section.spec.map(|spec| spec.kind) != Some(SectionKind::CommandList) {
        return Vec::new();
    }

    let lines = section.lines.iter();
    lines
        .filter_map(|line| SkippedArguments::on_line(context, line))
        .collect()
}

impl<'a> SkippedArguments<'a> {
    fn on_line(context: &RuleContext, line: &'a LineModel) -> Option<Self> {
        let command = counted_command(context, line)?;
        if command.kind != CommandKind::Draw {
            return None;
        }

        // XM115 reports the `;`.
        let value = before_semicolon(line.scanned.value?, context.text);
        let arguments = arguments(value, context.text);
        let is_skipped = arguments.len() > 1 && arguments.iter().any(|a| is_blank(*a));
        let starts_special = is_special(command, arguments[0].slice(context.text));

        (is_skipped && !starts_special).then_some(Self {
            line,
            command,
            value,
            arguments,
        })
    }

    pub(super) fn finding(&self) -> Finding {
        let positions: Vec<String> = (1..)
            .zip(&self.arguments)
            .filter(|(_, argument)| is_blank(**argument))
            .map(|(position, _)| position.to_string())
            .collect();

        Finding::new(
            self.value,
            format!(
                "`{}` skips argument{} {}: a skipped value crashes the game on 3DMigoto and early XXMI versions",
                self.command.name,
                if positions.len() == 1 { "" } else { "s" },
                positions.join(", ")
            ),
        )
    }

    /// Syntax errors in the arguments that are written.
    /// The parser stops at a blank one, so each of the others is parsed on its own.
    pub(super) fn argument_issues(&self, text: &str) -> Vec<Issue> {
        let mut parser = new_parser();
        let mut issues = Vec::new();

        for (index, argument) in self.arguments.iter().enumerate() {
            if is_blank(*argument) {
                continue;
            }

            // An indirect command takes its buffer first.
            let command = if self.command.indirect && index == 0 {
                "dispatchindirect"
            } else {
                "draw"
            };
            let before = format!("[CommandListProbe]\n{command} = ");
            let found = issues_between(&mut parser, &before, argument.slice(text), ", 0\n");

            issues.extend(found.into_iter().map(|issue| Issue {
                span: Span {
                    start: argument.start + issue.span.start,
                    end: argument.start + issue.span.end,
                },
                line: self.line.scanned.line,
                message: issue.message,
            }));
        }
        issues
    }
}

fn is_blank(argument: Span) -> bool {
    argument.start == argument.end
}
