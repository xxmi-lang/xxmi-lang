//! Syntax issues around a stray `else` or `endif`, which XM106 already reports.

use super::keywords::{FlowKeyword, flow_keyword};
use super::{Finding, RuleContext};
use crate::model::{LineModel, SectionModel};

/// The section's `else` and `endif` lines that XM106 reports as stray; `imbalances` are its findings.
/// A stray `elif` stays out: its condition can have an error of its own.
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
                Some(FlowKeyword::Else | FlowKeyword::Endif)
            )
        })
        .filter(|line| {
            let content = line.scanned.content;
            imbalances.iter().any(|found| found.span == content)
        })
        .collect()
}
