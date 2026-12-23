//! What a key read as a string really holds, told by the parser the DLL hands that string to.

use std::sync::LazyLock;

use regex::Regex;

use crate::cpp::{Call, cached_regex, find_calls, string_literal};
use crate::text::{is_word_byte, prefix_units};

/// How a parser's call site names the value type.
#[derive(Clone, Copy)]
enum ParsedAs {
    Type(&'static str),
    /// Any number of names of the `*Names` table passed to the parser;
    /// some parsers take signs or a hex mask as well.
    TableFlags,
    /// Whatever the `swscanf_s` format literal describes.
    ScanFormat,
}

/// The DLL functions that parse a fetched string, and what each makes of it.
const VALUE_PARSERS: &[(&str, ParsedAs)] = &[
    // util.h: a name of the DXGIFormats table.
    ("ParseFormatString", ParsedAs::Type("enum:DXGIFormats")),
    (
        "parse_fuzzy_numeric_match_expression",
        ParsedAs::Type("int-expr"),
    ),
    ("parse_masked_flags_field", ParsedAs::TableFlags),
    ("parse_enum_option_string", ParsedAs::TableFlags),
    // The caller decides what an unknown name means, so the table is not named:
    // `log_level` quietly falls back to the legacy options, and ZZMI ships `log_level = none`.
    ("lookup_enum_val", ParsedAs::Type("enum")),
    ("swscanf_s", ParsedAs::ScanFormat),
];

/// How far after a getter call a parser still belongs to its value.
/// Comments count (they are blanked, not removed), and `Iteration` has a long one before its scan.
const WINDOW_UNITS: usize = 800;

/// The buffer argument of `GetIniString`, `GetIniStringAndLog` and `GetPrivateProfileString`.
const BUFFER_ARG: usize = 3;

pub fn is_names_table(arg: &str) -> bool {
    arg.strip_suffix("Names")
        .is_some_and(|stem| !stem.is_empty() && stem.bytes().all(is_word_byte))
}

/// The type of the string `read` fetches for `key`, or `None` if no known parser consumes it.
pub fn parsed_type(code: &str, read: &Call, key: &str) -> Option<String> {
    if is_key_binding(code, key) {
        return Some("key-binding".to_string());
    }

    let buffer = read.arg(BUFFER_ARG).trim_start_matches('&');
    if buffer.is_empty() || !buffer.bytes().all(is_word_byte) {
        return None;
    }

    let mentions_buffer = cached_regex(&format!(r"(?-u:\b){buffer}(?-u:\b)"));
    let window = read.index..window_end(code, read.index);

    VALUE_PARSERS
        .iter()
        .flat_map(|(name, parsed_as)| {
            find_calls(code, name)
                .into_iter()
                .map(move |c| (c, parsed_as))
        })
        .filter(|(call, _)| window.contains(&call.index))
        .filter(|(call, _)| call.args.iter().any(|arg| mentions_buffer.is_match(arg)))
        .filter_map(|(call, parsed_as)| Some((call.index, type_name(*parsed_as, &call)?)))
        .min_by_key(|(index, _)| *index)
        .map(|(_, value_type)| value_type)
}

/// Bindings are registered in a loop long after the read, so the parser is found by the key name:
/// `RegisterKeyBinding(L"Back", key.c_str(), …)`.
fn is_key_binding(code: &str, key: &str) -> bool {
    find_calls(code, "RegisterKeyBinding")
        .iter()
        .any(|call| string_literal(call.arg(0)).as_deref() == Some(key))
}

/// Where the value read at `start` stops being the one in the buffer: at the next getter call.
fn window_end(code: &str, start: usize) -> usize {
    static NEXT_READ: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?-u:\b)GetIni(?-u:\w)*(?-u:\s)*\(").unwrap());

    let after = prefix_units(&code[start..], WINDOW_UNITS);
    let length = NEXT_READ
        .find(&after[1..])
        .map_or(after.len(), |next| next.start() + 1);
    start + length
}

fn type_name(parsed_as: ParsedAs, call: &Call) -> Option<String> {
    match parsed_as {
        ParsedAs::Type(name) => Some(name.to_string()),
        ParsedAs::TableFlags => Some(flags_type(call)),
        ParsedAs::ScanFormat => call
            .args
            .iter()
            .find_map(|arg| string_literal(arg))
            .and_then(|format| scanned_type(&format))
            .map(str::to_string),
    }
}

fn flags_type(call: &Call) -> String {
    match call.args.iter().find(|arg| is_names_table(arg)) {
        Some(table) => format!("flags:{table}"),
        None => "flags".to_string(),
    }
}

fn scanned_type(format: &str) -> Option<&'static str> {
    static INT_LIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^%d(,%d)+$").unwrap());
    static HEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^%[0-9]*l?x$").unwrap());

    if INT_LIST.is_match(format) {
        Some("int-list")
    } else if HEX.is_match(format) {
        Some("hex")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_read(code: &str) -> Option<String> {
        let read = &find_calls(code, "GetIniString")[0];
        parsed_type(code, read, "k")
    }

    #[test]
    fn a_parser_must_take_the_buffer_that_was_read() {
        let code = r#"GetIniString(id, L"k", 0, setting, 9); x = ParseFormatString(token, true);"#;
        assert_eq!(first_read(code), None);
    }

    #[test]
    fn a_parser_after_the_next_read_belongs_to_that_read() {
        let code = r#"GetIniString(id, L"k", 0, setting, 9);
            GetIniString(id, L"other", 0, setting, 9);
            parse_fuzzy_numeric_match_expression(setting, &x);"#;
        assert_eq!(first_read(code), None);
    }

    #[test]
    fn flags_without_a_names_table_stay_plain() {
        let code = r#"GetIniString(id, L"k", 0, &setting);
            parse_masked_flags_field(setting, &val, &mask, table);"#;
        assert_eq!(first_read(code).as_deref(), Some("flags"));
    }

    #[test]
    fn scan_formats_other_than_integer_lists_and_hex_are_not_typed() {
        assert_eq!(scanned_type("%d,%d,%d"), Some("int-list"));
        assert_eq!(scanned_type("%08lx"), Some("hex"));
        assert_eq!(scanned_type("%s %s %s"), None);
        assert_eq!(scanned_type("%d"), None);
    }
}
