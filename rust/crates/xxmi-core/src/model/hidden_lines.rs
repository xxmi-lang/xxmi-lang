//! The lines of a chunk that are fine, but that an error near them hides in the chunk's tree.

use crate::line_issues::{HiddenLine, ParsedCode};
use crate::scan::Span;

use super::collect::{ChunkAnalysis, analyse_tree};
use super::types::{Reference, Usage, VariableDeclaration};

/// Replaces what the chunk's tree says about the hidden lines with what their own trees say.
pub(super) fn adopt(analysis: &mut ChunkAnalysis, hidden: &[HiddenLine]) {
    if hidden.is_empty() {
        return;
    }

    let is_kept = |row: usize| hidden.binary_search_by_key(&row, |line| line.row).is_err();
    analysis
        .statements
        .retain(|(row, _)| is_kept(*row as usize));
    analysis.comments.retain(|(row, _)| is_kept(*row as usize));

    let is_kept = |span: Span| {
        let after = hidden.partition_point(|line| line.start <= span.start);
        after == 0 || span.start >= hidden[after - 1].end()
    };
    analysis.references.retain(|r| is_kept(r.span));
    analysis.usages.retain(|u| is_kept(u.span));
    analysis.variables.retain(|v| is_kept(v.span));

    for line in hidden {
        add_line(analysis, line);
    }
    analysis.sort();
}

fn add_line(analysis: &mut ChunkAnalysis, line: &HiddenLine) {
    let ParsedCode { text, code, tree } = &line.parsed;
    let own = analyse_tree(tree, text);
    let own_row = text[..code.start].matches('\n').count() as u32;

    // The rest is about the text around the line.
    let is_own = |span: Span| code.start <= span.start && span.end <= code.end;
    let place = |span: Span| Span {
        start: span.start - code.start + line.start,
        end: span.end - code.start + line.start,
    };

    let statements = own
        .statements
        .into_iter()
        .filter(|(row, _)| *row == own_row);
    analysis
        .statements
        .extend(statements.map(|(_, kind)| (line.row as u32, kind)));

    let comments = own.comments.into_iter().filter(|(row, _)| *row == own_row);
    analysis
        .comments
        .extend(comments.map(|(_, at)| (line.row as u32, at - code.start + line.start)));

    let references = own.references.into_iter().filter(|r| is_own(r.span));
    analysis.references.extend(references.map(|r| Reference {
        span: place(r.span),
        ..r
    }));

    let usages = own.usages.into_iter().filter(|u| is_own(u.span));
    analysis.usages.extend(usages.map(|u| Usage {
        span: place(u.span),
        ..u
    }));

    let variables = own.variables.into_iter().filter(|v| is_own(v.span));
    analysis
        .variables
        .extend(variables.map(|v| VariableDeclaration {
            span: place(v.span),
            ..v
        }));
}

impl ChunkAnalysis {
    fn sort(&mut self) {
        self.statements.sort_by_key(|(row, _)| *row);
        self.comments.sort_by_key(|(row, _)| *row);
        self.references.sort_by_key(|r| r.span.start);
        self.usages.sort_by_key(|u| u.span.start);
        self.variables.sort_by_key(|v| v.span.start);
    }
}

impl HiddenLine {
    fn end(&self) -> usize {
        let code = self.parsed.code;
        self.start + code.end - code.start
    }
}
