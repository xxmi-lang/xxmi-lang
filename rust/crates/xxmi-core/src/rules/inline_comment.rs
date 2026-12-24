//! XM115: a `;` comment after code on the same line.

use super::keywords::{flow_keyword, starts_with_keyword};
use super::{
    Finding, FixSpec, RuleContext, arguments, line_ending, line_start_indent, missing_file,
};
use crate::diagnostic::Severity;
use crate::model::{LineModel, SectionModel};
use crate::scan::Span;

pub fn check(context: &RuleContext) -> Vec<Finding> {
    let mut findings = Vec::new();
    for section in &context.file.sections {
        for line in &section.lines {
            let start = match line.scanned.value {
                Some(value) => comment_start(value.slice(context.text))
                    .map(|offset| value.start + offset)
                    .or_else(|| glued_comment(context, section, line)),
                None if is_local_declaration(line, context.text) => None,
                None if is_bare_command(context, line) => None,
                None => glued_comment(context, section, line),
            };
            let Some(start) = start else {
                continue;
            };

            let comment = Span {
                start,
                end: line.scanned.content.end,
            };
            // ParseCommandListFlowControl reads the comment with the line and rejects both.
            let is_flow = flow_keyword(line, context.text).is_some();
            // ParseIniStream: "a semicolon appearing in the middle of a line is *NOT* a comment".
            let message = if line.scanned.value.is_some() && !is_flow {
                "`;` after a value doesn't start a comment: the DLL keeps it in the value."
            } else {
                "`;` after code doesn't start a comment: the DLL rejects the line."
            };
            findings.push(Finding {
                span: comment,
                message: message.to_string(),
                fix: move_above(context.text, line.scanned.content, comment),
                severity: is_flow.then_some(Severity::Error),
            });
        }
    }
    findings
}

/// `local $x`: `ParseCommandListVariableAssignment` reads the name and ignores what follows.
fn is_local_declaration(line: &LineModel, text: &str) -> bool {
    starts_with_keyword(&line.scanned.content.slice(text).to_lowercase(), &["local"])
}

/// A command without a `=`, which XM108 reports: moving the comment away wouldn't mend the line.
fn is_bare_command(context: &RuleContext, line: &LineModel) -> bool {
    flow_keyword(line, context.text).is_none() && arguments::explains(context, line.scanned.line)
}

/// Offset in the file of a `;` glued to the code (`1;body`) where the grammar starts a comment.
/// Quoted text and URLs can hold a `;`, so only the tree tells.
fn glued_comment(context: &RuleContext, section: &SectionModel, line: &LineModel) -> Option<usize> {
    let start = line.comment?;
    let has_issue = section.issues.iter().any(|i| i.line == line.scanned.line);

    (!has_issue && !is_covered(context, section, line)).then_some(start)
}

/// Whether another rule reports the whole value with its `;`, or the DLL stops reading before it.
fn is_covered(context: &RuleContext, section: &SectionModel, line: &LineModel) -> bool {
    let (Some(spec), Some(name)) = (section.spec, line.command.as_deref()) else {
        return false;
    };
    let Some(key) = context.lookup.key(spec, name) else {
        return false;
    };

    match (spec.name.as_str(), name) {
        // XM207 and XM208: a file can have a `;` in its name, and they look for it.
        ("Include", "include") => true,
        ("Resource" | "Pool", "filename") => line
            .scanned
            .value
            .is_some_and(|value| !missing_file::is_windows_absolute(value.slice(context.text))),
        // `%08lx` stops at the `;`.
        ("Rendering", "fix_zrepair_depthtexturehash") => true,
        // XM113 and XM105 report the value; `%d,%d,…` stops at the `;`.
        _ => {
            matches!(key.value_type.as_str(), "hash" | "int-list")
                || key.value_type.starts_with("enum:")
        }
    }
}

/// The value up to its first `;`, for keys whose values never hold one.
pub(super) fn before_semicolon(value: Span, text: &str) -> Span {
    let written = value.slice(text);
    let code = written.split(';').next().unwrap_or(written);

    Span {
        start: value.start,
        end: value.start + code.trim_end_matches([' ', '\t']).len(),
    }
}

/// Offset in `value` of a `;` that opens a comment: the first one at the start or after a blank.
pub(super) fn comment_start(value: &str) -> Option<usize> {
    let bytes = value.as_bytes();
    (0..bytes.len()).find(|&i| bytes[i] == b';' && (i == 0 || matches!(bytes[i - 1], b' ' | b'\t')))
}

/// Replaces the line with its comment, then the code, keeping the indent.
/// A line that is only a comment after the `=` has no code to keep, so it gets no fix.
fn move_above(text: &str, content: Span, comment: Span) -> Option<FixSpec> {
    let code = text[content.start..comment.start].trim_end_matches([' ', '\t']);
    if code.ends_with('=') {
        return None;
    }

    let (_, indent) = line_start_indent(text, content.start);
    let eol = line_ending(text, content.start);
    Some(FixSpec {
        title: "Move the comment above the line".to_string(),
        span: content,
        new_text: format!("{}{eol}{indent}{code}", comment.slice(text)),
        also: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_needs_a_blank_before_it() {
        assert_eq!(comment_start("abc ; body"), Some(4));
        assert_eq!(comment_start("; body"), Some(0));
        assert_eq!(comment_start("abc\t;x"), Some(4));
        assert_eq!(comment_start("a;b.dds"), None);
        assert_eq!(comment_start("abc"), None);
    }
}
