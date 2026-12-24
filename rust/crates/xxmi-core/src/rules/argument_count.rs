//! XM108: a command written with the wrong number of comma-separated arguments,
//! or a draw command with a blank one.

use super::inline_comment::before_semicolon;
use super::skipped_argument::{SkippedArguments, skipped_arguments};
use super::{Finding, RuleContext};
use crate::model::LineModel;
use crate::scan::Span;
use crate::spec::{MatchKind, SectionKind, SpecCommand};

pub fn check(context: &RuleContext) -> Vec<Finding> {
    let mut findings = Vec::new();
    for section in &context.file.sections {
        if section.spec.map(|s| s.kind) != Some(SectionKind::CommandList) {
            continue;
        }

        let skipped = skipped_arguments(context, section);
        findings.extend(skipped.iter().map(SkippedArguments::finding));

        for line in &section.lines {
            if section.issues.iter().any(|i| i.line == line.scanned.line)
                || skipped
                    .iter()
                    .any(|s| s.line.scanned.line == line.scanned.line)
            {
                continue;
            }
            let Some(value_span) = line.scanned.value.filter(|v| v.start != v.end) else {
                continue;
            };
            let Some(command) = counted_command(context, line) else {
                continue;
            };
            let Some(expected) = command.arg_count else {
                continue;
            };

            // XM115 reports the `;`.
            let written = before_semicolon(value_span, context.text);
            if is_special(command, written.slice(context.text)) {
                continue;
            }

            let count = arguments(written, context.text).len();
            if count != expected {
                findings.push(Finding::new(
                    value_span,
                    format!(
                        "`{}` takes {expected} argument{}, got {count}",
                        command.name,
                        if expected == 1 { "" } else { "s" }
                    ),
                ));
            }
        }
    }
    findings
}

/// The command on this line, if the DLL reads a fixed number of arguments for it.
pub(super) fn counted_command(
    context: &RuleContext,
    line: &LineModel,
) -> Option<&'static SpecCommand> {
    let name = line.command.as_deref()?;
    let command = context.lookup.command(name)?;

    let is_counted = command.arg_count.is_some()
        && command.match_kind == MatchKind::Exact
        && command.name == name;
    is_counted.then_some(command)
}

/// Whether the value is one the command takes in place of arguments, such as `auto`.
pub(super) fn is_special(command: &SpecCommand, value: &str) -> bool {
    let lower = value.to_lowercase();
    command.values.iter().any(|v| match v.match_kind {
        MatchKind::Exact => lower == v.name,
        MatchKind::Prefix => lower.starts_with(&v.name),
    })
}

/// The arguments of a command value, trimmed: commas separate them outside parentheses and brackets.
pub(super) fn arguments(value: Span, text: &str) -> Vec<Span> {
    let mut depth = 0i32;
    let mut start = value.start;
    let mut found = Vec::new();

    for (offset, c) in value.slice(text).char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                let end = value.start + offset;
                found.push(trimmed(Span { start, end }, text));
                start = end + 1;
            }
            _ => {}
        }
    }

    let end = value.end;
    found.push(trimmed(Span { start, end }, text));
    found
}

fn trimmed(span: Span, text: &str) -> Span {
    let written = span.slice(text);
    let start = span.start + written.len() - written.trim_start().len();

    Span {
        start,
        end: start + written.trim().len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Vec<&str> {
        let value = Span {
            start: 0,
            end: text.len(),
        };
        let spans = arguments(value, text);
        spans.into_iter().map(|span| span.slice(text)).collect()
    }

    #[test]
    fn commas_inside_brackets_are_not_separators() {
        assert_eq!(split("a, b"), ["a", "b"]);
        assert_eq!(split("f(a, b), c[1, 2]"), ["f(a, b)", "c[1, 2]"]);
        assert_eq!(split("a"), ["a"]);
    }

    #[test]
    fn a_blank_argument_is_kept() {
        assert_eq!(split(", \t,0,"), ["", "", "0", ""]);
    }
}
