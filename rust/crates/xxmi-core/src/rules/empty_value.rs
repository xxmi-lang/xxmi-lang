//! XM110: `key =` with nothing after the `=`.

use super::unknown_key::is_ini_param;
use super::{Finding, RuleContext, comment_out_fix};
use crate::diagnostic::Severity;
use crate::model::{Access, LineModel, Reference, SectionModel, SymbolKind};
use crate::scan::Span;
use crate::spec::{ArgumentKind, CommandKind, SectionKind};

pub fn check(context: &RuleContext) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, section) in context.file.sections.iter().enumerate() {
        for line in &section.lines {
            let (Some(key), Some(value)) = (line.scanned.key, line.scanned.value) else {
                continue;
            };
            if value.start != value.end {
                continue;
            }

            let name = key.slice(context.text);
            // ParseIniKeyValLine warns "No value found" and drops the line,
            // so the key is never set. Before XXMI 0.2.0 it kept the line.
            let (message, severity) = if is_expression(context, index, section, line, key) {
                let message = format!(
                    "No value for `{name}`: this crashes the game on 3DMigoto and XXMI before 0.2.0; newer versions warn and ignore the line."
                );
                (message, Some(Severity::Error))
            } else {
                let message = format!("No value for `{name}`; the DLL warns and ignores the line.");
                (message, None)
            };

            let content = line.scanned.content;
            findings.push(Finding {
                span: content,
                message,
                fix: Some(comment_out_fix(content)),
                severity,
            });
        }
    }
    findings
}

/// Whether the DLL reads the value as an expression before anything else rejects the line:
/// `transform_operators_visit` crashed on an empty one.
fn is_expression(
    context: &RuleContext,
    index: usize,
    section: &SectionModel,
    line: &LineModel,
    key: Span,
) -> bool {
    let Some(spec) = section.spec.filter(|s| s.kind == SectionKind::CommandList) else {
        return false;
    };
    let Some(name) = line.command.as_deref() else {
        return false;
    };
    if context.lookup.key(spec, name).is_some() {
        return false;
    }

    if name.starts_with('$') {
        return is_known_variable(context, index, name, key);
    }
    let first = context
        .lookup
        .command(name)
        .filter(|command| command.kind == CommandKind::Draw)
        .and_then(|command| command.arguments.as_ref()?.kinds.first());
    is_ini_param(name) || first == Some(&ArgumentKind::Expression)
}

/// The DLL looks up the variable first. The tree has no reference on a line without a value.
pub(super) fn is_known_variable(
    context: &RuleContext,
    section: usize,
    name: &str,
    key: Span,
) -> bool {
    let variable = Reference {
        kind: SymbolKind::Variable,
        text: name.to_string(),
        span: key,
        section: Some(section),
        access: Access::Write,
    };
    context
        .symbols()
        .resolve_variable(&variable, context.file)
        .is_some()
}
