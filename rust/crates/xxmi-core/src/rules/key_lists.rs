//! Comma lists in key sections, which the DLL reads only with `type = cycle`.

use super::RuleContext;
use super::unknown_key::is_ini_param;
use crate::lookup::eq_caseless;
use crate::model::{Issue, LineModel, SectionModel, SymbolKind};
use crate::scan::Span;

const LIST_OUTSIDE_CYCLE: &str =
    "Syntax error: `,` in the value: only a key with `type = cycle` takes a list";
const TAB_STEP: &str = "Syntax error: a tab doesn't make a blank step: the DLL skips only spaces";

/// Settings a cycle reads as lists, next to variables, ini params and `ENUM_LISTS`
/// (`KeyOverrideCycle::ParseIniSection`).
const LIST_SETTINGS: [&str; 4] = ["transition", "release_transition", "condition", "run"];

/// The lists where a tab counts as text; numbers are read with `sscanf`, which skips it.
const TEXT_LISTS: [&str; 2] = ["condition", "run"];

/// Lists of enum names, which XM105 checks.
const ENUM_LISTS: [&str; 2] = ["transition_type", "release_transition_type"];

/// A list that the DLL doesn't read as written.
pub(super) struct RejectedList<'a> {
    pub line: &'a LineModel,
    span: Span,
    message: &'static str,
}

impl RejectedList<'_> {
    /// `None` for a list of enum names: XM105 reports it.
    pub(super) fn issue(&self) -> Option<Issue> {
        if has_command(self.line, &ENUM_LISTS) {
            return None;
        }

        Some(Issue {
            span: self.span,
            line: self.line.scanned.line,
            message: self.message.to_string(),
        })
    }
}

/// Lists outside a cycle, and tabs for a blank step in one.
/// The grammar takes both in a key section because it doesn't look at `type`,
/// but `Override::ParseIniSection` reads the whole value and rejects it.
pub(super) fn rejected_lists<'a>(
    context: &RuleContext,
    section: &'a SectionModel,
) -> Vec<RejectedList<'a>> {
    if !matches!(section.kind, Some(SymbolKind::Key | SymbolKind::Preset)) {
        return Vec::new();
    }

    let text = context.text;
    let is_cycle = section.kind == Some(SymbolKind::Key) && is_cycle(section, text);
    section
        .lines
        .iter()
        .filter(|line| is_listable(line))
        .filter_map(|line| {
            let list = list_span(line, text)?;
            let (span, message) = if is_cycle {
                (tab_step(line, list, text)?, TAB_STEP)
            } else {
                (list_comma(list, text)?, LIST_OUTSIDE_CYCLE)
            };

            Some(RejectedList {
                line,
                span,
                message,
            })
        })
        .collect()
}

/// Whether the DLL reads this line's value as a list of enum names, not as one name.
pub(super) fn is_enum_list(section: &SectionModel, line: &LineModel, text: &str) -> bool {
    section.kind == Some(SymbolKind::Key)
        && has_command(line, &ENUM_LISTS)
        && is_cycle(section, text)
}

/// The list's items as `KeyOverrideCycleParam::next` splits them; it skips spaces, not tabs.
pub(super) fn items(value: Span, text: &str) -> impl Iterator<Item = Span> {
    let mut start = value.start;
    value.slice(text).split(',').map(move |written| {
        let item = written.trim_matches(' ');
        let item_start = start + written.len() - written.trim_start_matches(' ').len();
        start += written.len() + 1;

        Span {
            start: item_start,
            end: item_start + item.len(),
        }
    })
}

/// The DLL drops a key with no value and keeps the first of the others.
fn is_cycle(section: &SectionModel, text: &str) -> bool {
    section
        .lines
        .iter()
        .filter(|line| has_command(line, &["type"]))
        .filter_map(|line| line.scanned.value)
        .map(|value| value.slice(text))
        .find(|value| !value.is_empty())
        .is_some_and(|value| eq_caseless(value, "cycle"))
}

fn has_command(line: &LineModel, names: &[&str]) -> bool {
    line.command
        .as_deref()
        .is_some_and(|command| names.contains(&command))
}

fn is_listable(line: &LineModel) -> bool {
    line.command
        .as_deref()
        .is_some_and(|command| command.starts_with('$') || is_ini_param(command))
        || has_command(line, &LIST_SETTINGS)
        || has_command(line, &ENUM_LISTS)
}

/// The value without a comment after it.
fn list_span(line: &LineModel, text: &str) -> Option<Span> {
    let value = line.scanned.value?;
    let end = line.comment.unwrap_or(value.end);
    let code = text.get(value.start..end)?.trim_end();

    Some(Span {
        start: value.start,
        end: value.start + code.len(),
    })
}

/// The first comma that isn't between the arguments of a call such as `PoolA->Find($a, 1)`.
fn list_comma(list: Span, text: &str) -> Option<Span> {
    let mut depth = 0_usize;
    let offset = list.slice(text).find(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        c == ',' && depth == 0
    })?;
    let start = list.start + offset;

    Some(Span {
        start,
        end: start + 1,
    })
}

fn tab_step(line: &LineModel, list: Span, text: &str) -> Option<Span> {
    if !has_command(line, &TEXT_LISTS) {
        return None;
    }

    items(list, text).find(|item| {
        let written = item.slice(text);
        !written.is_empty() && written.trim().is_empty()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_are_split_at_commas_without_their_spaces() {
        let text = "x = linear, cosine ,,";
        let value = Span {
            start: 4,
            end: text.len(),
        };

        let found: Vec<&str> = items(value, text).map(|item| item.slice(text)).collect();
        assert_eq!(found, ["linear", "cosine", "", ""]);
    }

    #[test]
    fn only_a_comma_outside_a_call_makes_a_list() {
        let comma = |text: &str| {
            let list = Span {
                start: 0,
                end: text.len(),
            };
            list_comma(list, text).map(|span| span.start)
        };

        assert_eq!(comma("0,1"), Some(1));
        assert_eq!(comma("PoolA->Find($a, (1)) == 1"), None);
        assert_eq!(comma("PoolA->Find($a, 1) == 1, $b"), Some(23));
    }
}
