//! XM116: a `match_*_flags` value the DLL rejects, which leaves the filter out of the match.

use super::inline_comment::before_semicolon;
use super::{Finding, FixSpec, RuleContext, replace_fix};
use crate::lookup::eq_caseless;
use crate::model::{LineModel, SectionModel};
use crate::scan::Span;
use crate::suggest::did_you_mean;

/// The keys `parse_masked_flags_field` reads; the other `flags:` keys have parsers of their own.
const KEYS: [&str; 3] = [
    "match_bind_flags",
    "match_cpu_access_flags",
    "match_misc_flags",
];

const SIGNS: [char; 2] = ['+', '-'];
const BLANKS: [char; 2] = [' ', '\t'];

pub fn check(context: &RuleContext) -> Vec<Finding> {
    let mut findings = Vec::new();
    for section in &context.file.sections {
        for line in &section.lines {
            findings.extend(line_findings(context, section, line));
        }
    }
    findings
}

/// What is wrong with the flags on this line; empty for any other key.
pub(super) fn line_findings(
    context: &RuleContext,
    section: &SectionModel,
    line: &LineModel,
) -> Vec<Finding> {
    let Some(tables) = FlagTables::of(context, section, line) else {
        return Vec::new();
    };
    let Some(value) = line.scanned.value else {
        return Vec::new();
    };

    // XM115 reports the `;` itself.
    let code = before_semicolon(value, context.text);
    let written = code.slice(context.text);
    if written == "0" || is_hex_mask(written) {
        return Vec::new();
    }
    if written.starts_with(|c: char| c.is_ascii_digit()) {
        return vec![rejected_number(code, written, tables.key)];
    }

    let words = words(written);
    let mut findings = separator_findings(code, written, &words);
    findings.extend(flag_findings(code, &words, &tables));
    findings
}

/// The flag names of the key on a line, and those of the two keys they are mistaken for.
struct FlagTables {
    key: &'static str,
    own: Vec<&'static str>,
    others: Vec<(&'static str, Vec<&'static str>)>,
}

impl FlagTables {
    fn of(context: &RuleContext, section: &SectionModel, line: &LineModel) -> Option<Self> {
        let spec = section.spec?;
        let written = line.scanned.key?.slice(context.text);
        let key = KEYS.into_iter().find(|key| eq_caseless(key, written))?;

        let names = |key: &str| -> Option<Vec<&'static str>> {
            let value_type = &context.lookup.key(spec, key)?.value_type;
            let table = context
                .lookup
                .enum_table(value_type.strip_prefix("flags:")?)?;
            Some(table.values.iter().map(|v| v.name.as_str()).collect())
        };
        Some(Self {
            key,
            own: names(key)?,
            others: KEYS
                .into_iter()
                .filter(|other| *other != key)
                .filter_map(|other| Some((other, names(other)?)))
                .collect(),
        })
    }

    fn own_name(&self, name: &str) -> Option<&'static str> {
        self.own.iter().copied().find(|own| eq_caseless(own, name))
    }

    /// The key whose table has `name`, if it isn't this one.
    fn other_key(&self, name: &str) -> Option<&'static str> {
        self.others
            .iter()
            .find(|(_, names)| names.iter().any(|other| eq_caseless(other, name)))
            .map(|(key, _)| *key)
    }

    fn knows(&self, name: &str) -> bool {
        self.own_name(name).is_some() || self.other_key(name).is_some()
    }
}

/// `0x%x%n / 0x%x%n`: a number, or a number and a mask, up to the end of the value.
fn is_hex_mask(written: &str) -> bool {
    let Some(rest) = after_hex(written) else {
        return false;
    };
    let mask = rest.trim_start().strip_prefix('/').map(str::trim_start);

    rest.is_empty() || mask.and_then(after_hex) == Some("")
}

/// What follows a `0x%x`: `%x` itself skips blanks and takes a sign and a second `0x`.
fn after_hex(text: &str) -> Option<&str> {
    let number = text.strip_prefix("0x")?.trim_start();
    let number = number.strip_prefix(SIGNS).unwrap_or(number);
    let digits = number
        .strip_prefix("0x")
        .or_else(|| number.strip_prefix("0X"))
        .unwrap_or(number);

    let rest = digits.trim_start_matches(|c: char| c.is_ascii_hexdigit());
    (rest.len() < digits.len()).then_some(rest)
}

/// A run of non-blank characters and its offset in the value.
type Word<'a> = (usize, &'a str);

fn words(written: &str) -> Vec<Word<'_>> {
    let mut offset = 0;
    let mut words = Vec::new();
    for word in written.split(BLANKS) {
        if !word.is_empty() {
            words.push((offset, word));
        }
        offset += word.len() + 1;
    }
    words
}

fn span_at(code: Span, offset: usize, length: usize) -> Span {
    Span {
        start: code.start + offset,
        end: code.start + offset + length,
    }
}

/// The DLL splits on every single space: a tab stays in the flag, a second space makes an empty one.
fn separator_findings(code: Span, written: &str, words: &[Word]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for pair in words.windows(2) {
        let start = pair[0].0 + pair[0].1.len();
        let end = pair[1].0;
        if &written[start..end] == " " {
            continue;
        }

        let span = span_at(code, start, end - start);
        findings.push(Finding {
            span,
            message:
                "Flags must be separated by one space: the DLL rejects a tab or a second space."
                    .to_string(),
            fix: Some(FixSpec {
                title: "Replace with one space".to_string(),
                span,
                new_text: " ".to_string(),
                also: Vec::new(),
            }),
            severity: None,
        });
    }
    findings
}

fn rejected_number(code: Span, written: &str, key: &str) -> Finding {
    let message = format!(
        "Invalid {key} value \"{written}\": a number must be written as `0x20`, or as `0x20 / 0x28` with a mask."
    );
    Finding::new(code, message)
}

fn flag_findings(code: Span, words: &[Word], tables: &FlagTables) -> Vec<Finding> {
    let mut seen = Vec::new();
    let mut findings = Vec::new();
    for (offset, word) in words {
        let span = span_at(code, *offset, word.len());
        let name = word.strip_prefix(SIGNS).unwrap_or(word);

        let Some(known) = tables.own_name(name) else {
            findings.push(rejected_flag(span, word, name, tables));
            continue;
        };
        if seen.contains(&known) {
            let message =
                format!("Flag \"{name}\" is given twice: the DLL rejects a repeated flag.");
            findings.push(Finding::new(span, message));
        }
        seen.push(known);
    }
    findings
}

/// The finding for a word that is not in the key's own table.
fn rejected_flag(span: Span, word: &str, name: &str, tables: &FlagTables) -> Finding {
    if name.is_empty() {
        let message = format!("`{word}` must be written directly before its flag, with no space.");
        return Finding::new(span, message);
    }
    if let Some(separated) = separated(word, tables) {
        return glued_flags(span, word, separated);
    }

    let invalid = format!("Invalid {} flag \"{word}\"", tables.key);
    if let Some(other) = tables.other_key(name) {
        return Finding::new(span, format!("{invalid}: it belongs to {other}."));
    }
    let sign = &word[..word.len() - name.len()];
    Finding {
        span,
        message: format!(
            "{invalid}.{}",
            did_you_mean(name, tables.own.iter().copied())
        ),
        fix: replace_fix(span, name, &tables.own, sign),
        severity: None,
    }
}

fn glued_flags(span: Span, word: &str, separated: String) -> Finding {
    Finding {
        span,
        message: format!(
            "Flags must be separated by a space: the DLL reads \"{word}\" as one flag."
        ),
        fix: Some(FixSpec {
            title: format!("Change to `{separated}`"),
            span,
            new_text: separated,
            also: Vec::new(),
        }),
        severity: None,
    }
}

/// `write-read` as `write -read`, if at least one part is a flag of any of the keys.
fn separated(word: &str, tables: &FlagTables) -> Option<String> {
    let name = word.strip_prefix(SIGNS).unwrap_or(word);
    let parts: Vec<&str> = name.split(SIGNS).collect();
    let glued = parts.len() > 1
        && parts.iter().all(|part| !part.is_empty())
        && parts.iter().any(|part| tables.knows(part));

    let sign = &word[..word.len() - name.len()];
    glued.then(|| format!("{sign}{}", name.replace('+', " +").replace('-', " -")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_values_with_an_optional_mask_are_read() {
        for written in ["0x20", "0x20 / 0x28", "0x20/0x28", "0x0/  0xFF", "0x-1"] {
            assert!(is_hex_mask(written), "{written}");
        }
    }

    #[test]
    fn other_numbers_are_not() {
        for written in [
            "32",
            "0X20",
            "0x",
            "0x20 /",
            "0x20 0x28",
            "0x20 / 28",
            "0x2g",
        ] {
            assert!(!is_hex_mask(written), "{written}");
        }
    }

    #[test]
    fn words_keep_their_offsets() {
        assert_eq!(words("a  bc\td"), [(0, "a"), (3, "bc"), (6, "d")]);
        assert!(words("").is_empty());
    }
}
