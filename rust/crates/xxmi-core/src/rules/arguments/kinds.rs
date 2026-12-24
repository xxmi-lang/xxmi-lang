//! What fits in the place of an argument:
//! the grammar decides where the DLL has an expression or target parser for it.

use tree_sitter::Parser;

use super::{members, targets};
use crate::line_issues::issues_between;
use crate::lookup::{Lookup, eq_caseless};
use crate::parse::new_parser;
use crate::rules::enum_value::strip_format_prefix;
use crate::spec::ArgumentKind;

/// The argument kind as a message names it.
pub fn describe(kind: ArgumentKind) -> &'static str {
    match kind {
        ArgumentKind::Expression => "a number or expression",
        ArgumentKind::Target => "a resource or slot",
        ArgumentKind::Variable => "a variable",
        ArgumentKind::Number => "a plain number",
        ArgumentKind::Option => "an option",
        ArgumentKind::Section => "a section",
        ArgumentKind::Format => "a DXGI format",
    }
}

/// Parses arguments on their own; the parser is made when the first one needs it.
pub struct Probe<'a> {
    parser: Option<Parser>,
    keep_going: &'a dyn Fn() -> bool,
}

impl<'a> Probe<'a> {
    pub fn new(keep_going: &'a dyn Fn() -> bool) -> Self {
        Self {
            parser: None,
            keep_going,
        }
    }

    /// Whether the grammar reads `code` between `before` and `after` on a command-list line.
    /// A cancelled parse counts as a no: what the rule finds is dropped then.
    pub fn accepts(&mut self, before: &str, code: &str, after: &str) -> bool {
        let parser = self.parser.get_or_insert_with(new_parser);
        let before = format!("[CommandListProbe]\n{before}");
        let after = format!("{after}\n");
        let issues = issues_between(parser, &before, code, &after, self.keep_going);
        issues.is_ok_and(|issues| issues.is_empty())
    }

    /// Whether `code`, which isn't blank, can stand where the DLL wants a `kind`.
    /// Options and sections depend on the command, so they always fit here.
    pub fn fits(&mut self, kind: ArgumentKind, code: &str, lookup: &Lookup) -> bool {
        match kind {
            ArgumentKind::Expression => is_plain(code) || self.accepts("$probe = ", code, ""),
            // Most faulty lines set a variable: no need to ask the grammar about its name.
            ArgumentKind::Target if code.starts_with('$') || targets::is_impossible(code) => false,
            ArgumentKind::Target => {
                self.is_target(code)
                    || members::split(code).is_some_and(|(resource, _)| self.is_target(resource))
            }
            ArgumentKind::Variable => {
                code.starts_with('$') && self.accepts("store = ", code, ", ResourceProbe, 0")
            }
            ArgumentKind::Number => is_number(code),
            ArgumentKind::Format => is_format(code, lookup),
            ArgumentKind::Option | ArgumentKind::Section => true,
        }
    }

    fn is_target(&mut self, code: &str) -> bool {
        self.accepts("checktextureoverride = ", code, "")
    }
}

/// An unsigned integer or a variable without a namespace: no need to ask the grammar.
fn is_plain(code: &str) -> bool {
    let name = code.strip_prefix('$');
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';

    match name {
        Some(name) => {
            name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(is_word)
        }
        None => !code.is_empty() && code.bytes().all(|b| b.is_ascii_digit()),
    }
}

/// A number as `swscanf` reads it in full with `0x%x` or `%f`.
pub(super) fn is_number(code: &str) -> bool {
    match code.strip_prefix("0x").or_else(|| code.strip_prefix("0X")) {
        Some(digits) => !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_hexdigit()),
        None => code.parse::<f32>().is_ok(),
    }
}

/// `ParseFormatString`: a number, or a name with an optional prefix.
fn is_format(code: &str, lookup: &Lookup) -> bool {
    let name = strip_format_prefix(code);
    let is_known = || {
        let table = lookup.enum_table("DXGIFormats");
        table.is_none_or(|table| table.values.iter().any(|v| eq_caseless(&v.name, name)))
    };

    code.bytes().all(|b| b.is_ascii_digit()) || is_known()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::bundled_lookup;

    fn fitting(kind: ArgumentKind, codes: &[&'static str]) -> Vec<&'static str> {
        let mut probe = Probe::new(&|| true);
        let fits = |code: &&&str| probe.fits(kind, code, bundled_lookup());
        codes.iter().filter(fits).copied().collect()
    }

    #[test]
    fn an_expression_is_whatever_a_variable_takes() {
        let valid = [
            "1",
            "$a",
            "$\\ns\\a",
            "x",
            "-1.5",
            "ResourceA",
            "(1 + $a) * 2",
            "sin(1)",
        ];
        assert_eq!(fitting(ArgumentKind::Expression, &valid), valid);

        let invalid = ["foo", "1 2", "1 +", "(1+)", "()", "1)", "\"a\"", "= 1"];
        assert_eq!(fitting(ArgumentKind::Expression, &invalid), [""; 0]);
    }

    #[test]
    fn a_target_is_one_resource_or_slot() {
        let valid = [
            "ResourceA",
            "ps-t0",
            "o0",
            "oD",
            "vb0",
            "PoolA[$i]",
            "null",
            "vb0->offset",
            "@ResourceA",
        ];
        assert_eq!(fitting(ArgumentKind::Target, &valid), valid);

        let invalid = ["0", "$a", "o", "foo", "ps-t0 ps-t1", "ps-t0,", "$a->size"];
        assert_eq!(fitting(ArgumentKind::Target, &invalid), [""; 0]);
    }

    #[test]
    fn a_variable_can_be_in_a_pool() {
        let valid = ["$a", "$\\ns\\a", "$PoolA[$i]"];
        assert_eq!(fitting(ArgumentKind::Variable, &valid), valid);

        let invalid = ["0", "x", "ResourceA", "$a $b"];
        assert_eq!(fitting(ArgumentKind::Variable, &invalid), [""; 0]);
    }

    #[test]
    fn numbers_and_formats_are_read_in_full() {
        assert_eq!(
            fitting(
                ArgumentKind::Number,
                &["1", "-0.5", "0xff", "0x", "1a", "$a", "1,"]
            ),
            ["1", "-0.5", "0xff"]
        );
        assert_eq!(
            fitting(
                ArgumentKind::Format,
                &["28", "R8_UINT", "DXGI_FORMAT_R8_UINT", "R8_FOO"]
            ),
            ["28", "R8_UINT", "DXGI_FORMAT_R8_UINT"]
        );
    }
}
