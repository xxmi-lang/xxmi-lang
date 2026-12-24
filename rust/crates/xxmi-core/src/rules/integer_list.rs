//! XM117: an integer list the DLL reads only in part, or not at all.

use super::inline_comment::before_semicolon;
use super::{Finding, RuleContext};
use crate::diagnostic::Severity;
use crate::lookup::eq_caseless;
use crate::model::{LineModel, SectionModel};

/// `%d,%d,…` in the DLL has this many conversions.
const MAX_NUMBERS: usize = 10;

pub fn check(context: &RuleContext) -> Vec<Finding> {
    let sections = context.file.sections.iter();
    sections
        .flat_map(|section| section.lines.iter().map(move |line| (section, line)))
        .filter_map(|(section, line)| line_finding(context, section, line))
        .collect()
}

/// What the DLL drops from the list on this line; `None` for any other key.
pub(super) fn line_finding(
    context: &RuleContext,
    section: &SectionModel,
    line: &LineModel,
) -> Option<Finding> {
    let key = line.scanned.key?.slice(context.text);
    let spec = context.lookup.key(section.spec?, key)?;
    if spec.value_type != "int-list" {
        return None;
    }

    // The DLL stops reading at a `;`, so a comment does no harm here.
    let code = before_semicolon(line.scanned.value?, context.text);
    let written = code.slice(context.text);
    // XM110 and XM115 own the empty value and the one that is only a comment.
    if written.is_empty() {
        return None;
    }

    let (severity, message) = classify(&spec.name, written)?;
    Some(Finding {
        span: code,
        message,
        fix: None,
        severity: Some(severity),
    })
}

/// Only `iteration` ends its list at the first number below 1:
/// an override left with no number then never applies.
/// `filter_refresh_rate` stores whatever it reads.
fn classify(key: &str, written: &str) -> Option<(Severity, String)> {
    let is_iteration = eq_caseless(key, "iteration");
    let kept = kept_part(written, is_iteration);
    let lost = written[kept.len()..].trim_matches([',', ' ', '\t']);
    if lost.is_empty() && !kept.is_empty() {
        return None;
    }

    let above_zero = if is_iteration { " above 0" } else { "" };
    let expected = format!(
        "{key} takes up to {MAX_NUMBERS} whole numbers{above_zero}, with a comma directly after each"
    );
    Some(match (kept, is_iteration) {
        ("", true) => (
            Severity::Error,
            format!(
                "The DLL reads no iteration from \"{written}\", so this override never applies: {expected}."
            ),
        ),
        ("", false) => (
            Severity::Warning,
            format!("The DLL reads no number from \"{written}\": {expected}."),
        ),
        _ => (
            Severity::Warning,
            format!("The DLL reads only \"{kept}\" of \"{written}\": {expected}."),
        ),
    })
}

/// The start of `written` up to the last number the DLL uses.
fn kept_part(written: &str, ends_below_one: bool) -> &str {
    let mut kept = 0;
    let mut rest = written;
    for _ in 0..MAX_NUMBERS {
        let Some((number, after)) = read_number(rest) else {
            break;
        };
        if ends_below_one && !is_above_zero(number) {
            break;
        }

        kept = written.len() - after.len();
        let Some(next) = after.strip_prefix(',') else {
            break;
        };
        rest = next;
    }
    &written[..kept]
}

/// `%d`: skips blanks, then takes an optional sign and digits. Returns the number and what follows.
fn read_number(text: &str) -> Option<(&str, &str)> {
    let number = text.trim_start();
    let digits = number.strip_prefix(['+', '-']).unwrap_or(number);
    let after = digits.trim_start_matches(|c: char| c.is_ascii_digit());

    let length = number.len() - after.len();
    (after.len() < digits.len()).then(|| (&number[..length], after))
}

fn is_above_zero(number: &str) -> bool {
    !number.starts_with('-') && number.bytes().any(|b| matches!(b, b'1'..=b'9'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn severity(key: &str, written: &str) -> Option<Severity> {
        classify(key, written).map(|(severity, _)| severity)
    }

    #[test]
    fn lists_read_to_the_end_pass() {
        for written in [
            "1",
            "007",
            "+1",
            "1,2,3",
            "1, 2",
            "1,2,",
            "1,2,3,4,5,6,7,8,9,10",
        ] {
            assert_eq!(severity("iteration", written), None, "{written}");
        }
        assert_eq!(severity("filter_refresh_rate", "60,0,-1"), None);
    }

    #[test]
    fn partly_read_lists_keep_their_first_numbers() {
        let cases = [
            ("1.5", "1"),
            ("1,2.5", "1,2"),
            ("1 ,2", "1"),
            ("1,,2", "1"),
            ("2,0,3", "2"),
            ("1,2,3,4,5,6,7,8,9,10,11", "1,2,3,4,5,6,7,8,9,10"),
        ];
        for (written, kept) in cases {
            assert_eq!(kept_part(written, true), kept, "{written}");
            assert_eq!(severity("iteration", written), Some(Severity::Warning));
        }
        assert_eq!(kept_part("0x10", false), "0");
    }

    #[test]
    fn an_iteration_without_a_number_is_an_error() {
        for written in ["0x10", "0", "-1", "abc", ",1"] {
            assert_eq!(severity("iteration", written), Some(Severity::Error));
        }
        assert_eq!(
            severity("filter_refresh_rate", "abc"),
            Some(Severity::Warning)
        );
    }
}
