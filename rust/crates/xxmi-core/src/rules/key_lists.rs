//! Comma lists in key sections, which the DLL reads only with `type = cycle`.

use super::RuleContext;
use crate::lookup::eq_caseless;
use crate::model::{Issue, LineModel, SectionModel, SymbolKind};
use crate::scan::Span;

const TRAILING_COMMA: &str =
    "Syntax error: `,` after the value: only a key with `type = cycle` takes a list";

/// Settings a cycle reads as lists, next to variables, ini params and `ENUM_LISTS`
/// (`KeyOverrideCycle::ParseIniSection`).
const LIST_SETTINGS: [&str; 4] = ["transition", "release_transition", "condition", "run"];

/// Lists of enum names, which XM105 checks in every key section.
const ENUM_LISTS: [&str; 2] = ["transition_type", "release_transition_type"];

/// Commas at the end of a value in a key section that isn't a cycle.
/// The grammar takes them because it doesn't look at `type`,
/// but `Override::ParseIniSection` reads the whole value and rejects it.
pub(super) fn trailing_comma_issues(context: &RuleContext, section: &SectionModel) -> Vec<Issue> {
    if section.kind != Some(SymbolKind::Key) || is_cycle(section, context.text) {
        return Vec::new();
    }

    section
        .lines
        .iter()
        .filter(|line| {
            line.statement.as_deref() == Some("key_assignment_statement")
                || has_command(line, &LIST_SETTINGS)
        })
        .filter(|line| !section.issues.iter().any(|i| i.line == line.scanned.line))
        .filter_map(|line| {
            Some(Issue {
                span: trailing_comma(line, context.text)?,
                line: line.scanned.line,
                message: TRAILING_COMMA.to_string(),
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

/// The comma that ends the value, not counting a comment after it.
fn trailing_comma(line: &LineModel, text: &str) -> Option<Span> {
    let value = line.scanned.value?;
    let end = line.comment.unwrap_or(value.end);
    let code = text.get(value.start..end)?.trim_end();
    let start = value.start + code.strip_suffix(',')?.len();

    Some(Span {
        start,
        end: start + 1,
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
}
