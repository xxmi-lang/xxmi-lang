//! An empty `()` in an expression.
//!
//! Until XXMI commit c4e3a449, `transform_operators_visit` read past the end of an empty expression.

/// The versions that crash on an empty expression.
pub(super) const CRASHING_VERSIONS: &str = "3DMigoto and XXMI before 1.1.0";

pub(super) const PROBLEM: &str =
    "an empty `()`, which crashes the game on 3DMigoto and XXMI before 1.1.0";

/// Whether `code` would be fine with a value in its empty groups:
/// the DLL reports most other mistakes before it gets to them.
pub(super) fn is_the_issue(code: &str, mut is_valid: impl FnMut(&str) -> bool) -> bool {
    filled(code).is_some_and(|filled| is_valid(&filled))
}

/// `code` with a `0` in each empty group; `None` if it has no such group,
/// or if a group follows another without an operator, which no value can mend.
/// The parentheses of a call such as `ResourceA->size()` are no group.
fn filled(code: &str) -> Option<String> {
    let mut found = String::new();
    let mut rest = code;
    let mut has_group = false;

    while let Some(open) = rest.find('(') {
        let (before, group) = rest.split_at(open);
        let inside = &group[1..];
        let is_call = before.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        let is_empty = inside.trim_start_matches([' ', '\t']).starts_with(')');
        if before.trim_end_matches([' ', '\t']).ends_with(')') {
            return None;
        }

        found.push_str(before);
        found.push('(');
        if is_empty && !is_call {
            found.push('0');
            has_group = true;
        }
        rest = inside;
    }

    found.push_str(rest);
    has_group.then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_group_is_filled() {
        assert_eq!(filled("1 + ( )"), Some("1 + (0 )".to_string()));
        assert_eq!(filled("(()) + sin(1)"), Some("((0)) + sin(1)".to_string()));
        assert_eq!(filled("ResourceA->size()"), None);
        assert_eq!(filled("() ()"), None);
    }
}
