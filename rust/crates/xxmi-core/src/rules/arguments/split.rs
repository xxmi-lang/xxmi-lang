//! Splitting a value into arguments the way the DLL's readers do.

use crate::scan::{Span, trim_blanks};

/// The parts between commas, also those inside brackets, trimmed.
pub fn at_commas(value: Span, text: &str) -> Vec<Span> {
    split(value, text, |c, _| c == ',')
}

/// The parts between commas that stand outside brackets and quotes, trimmed.
pub fn at_outer_commas(value: Span, text: &str) -> Vec<Span> {
    split(value, text, |c, is_outside| c == ',' && is_outside)
}

/// The parts between single spaces: two in a row leave a blank part.
pub fn at_spaces(value: Span, text: &str) -> Vec<Span> {
    let mut start = value.start;
    let parts = value.slice(text).split(' ').map(|part| {
        let span = Span {
            start,
            end: start + part.len(),
        };
        start += part.len() + 1;
        span
    });
    parts.collect()
}

/// The parts between blanks that stand outside brackets and quotes.
pub fn words(value: Span, text: &str) -> Vec<Span> {
    let mut parts = split(value, text, |c, is_outside| {
        matches!(c, ' ' | '\t') && is_outside
    });
    parts.retain(|part| !is_blank(*part));
    parts
}

pub fn is_blank(part: Span) -> bool {
    part.start == part.end
}

/// Whether every bracket is closed, and none before it is opened.
pub fn is_balanced(written: &str) -> bool {
    let mut depth = 0i32;
    for c in written.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    depth == 0
}

fn split(value: Span, text: &str, is_separator: impl Fn(char, bool) -> bool) -> Vec<Span> {
    let mut depth = 0i32;
    let mut is_quoted = false;
    let mut start = value.start;
    let mut parts = Vec::new();

    for (offset, c) in value.slice(text).char_indices() {
        if is_separator(c, depth == 0 && !is_quoted) {
            let end = value.start + offset;
            parts.push(trim_blanks(text.as_bytes(), Span { start, end }));
            start = end + 1;
        }

        match c {
            '"' => is_quoted = !is_quoted,
            '(' | '[' if !is_quoted => depth += 1,
            ')' | ']' if !is_quoted => depth -= 1,
            _ => {}
        }
    }

    let end = value.end;
    parts.push(trim_blanks(text.as_bytes(), Span { start, end }));
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(text: &str, split: fn(Span, &str) -> Vec<Span>) -> Vec<&str> {
        let value = Span {
            start: 0,
            end: text.len(),
        };
        let spans = split(value, text);
        spans.into_iter().map(|span| span.slice(text)).collect()
    }

    #[test]
    fn only_a_draw_command_splits_inside_brackets() {
        assert_eq!(
            parts("f(a, b), c[1, 2]", at_outer_commas),
            ["f(a, b)", "c[1, 2]"]
        );
        assert_eq!(parts("f(a, b), 0", at_commas), ["f(a", "b)", "0"]);
        assert_eq!(parts("a", at_commas), ["a"]);
    }

    #[test]
    fn a_blank_argument_is_kept() {
        assert_eq!(parts(", \t,0,", at_commas), ["", "", "0", ""]);
        assert_eq!(parts("a  b", at_spaces), ["a", "", "b"]);
    }

    #[test]
    fn words_keep_an_index_together() {
        assert_eq!(
            parts("copy  PoolA[$i + 1]", words),
            ["copy", "PoolA[$i + 1]"]
        );
    }

    #[test]
    fn a_bracket_that_closes_nothing_is_not_balanced() {
        assert!(is_balanced("f(a[1])"));
        assert!(!is_balanced("(1"));
        assert!(!is_balanced(")("));
    }
}
