//! Line-start keyword tests shared by the syntax and flow rules.

use super::inline_comment::before_semicolon;
use crate::model::{LineModel, SectionModel};
use crate::spec::SectionKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowKeyword {
    If,
    Elif,
    Else,
    Endif,
}

impl FlowKeyword {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::If => "if",
            Self::Elif => "elif",
            Self::Else => "else",
            Self::Endif => "endif",
        }
    }
}

/// Flow-control keyword a command-list line starts with (`ParseCommandListFlowControl`).
/// It counts as one even where a `;` (XM115) or a tab (XM108) makes the DLL reject the line.
pub fn flow_keyword(line: &LineModel, text: &str) -> Option<FlowKeyword> {
    let first = text.as_bytes()[line.scanned.content.start].to_ascii_lowercase();
    if first != b'i' && first != b'e' {
        return None;
    }
    let content = before_semicolon(line.scanned.content, text)
        .slice(text)
        .to_lowercase();

    if starts_with_keyword(&content, &["if"]) {
        Some(FlowKeyword::If)
    } else if starts_with_keyword(&content, &["elif"]) || starts_with_else_if(&content) {
        Some(FlowKeyword::Elif)
    } else if content == "else" {
        Some(FlowKeyword::Else)
    } else if content == "endif" {
        Some(FlowKeyword::Endif)
    } else {
        None
    }
}

/// The keyword as the line spells it: an `elif` can be written `else if`.
pub fn written_keyword(keyword: FlowKeyword, content: &str) -> &str {
    let length = else_if_length(content)
        .filter(|_| keyword == FlowKeyword::Elif)
        .unwrap_or(keyword.as_str().len());
    &content[..length]
}

fn starts_with_else_if(content: &str) -> bool {
    else_if_length(content).is_some_and(|length| content[length..].starts_with(char::is_whitespace))
}

/// Length of an `else if` at the start, with any blanks between its words.
fn else_if_length(content: &str) -> Option<usize> {
    let (first, rest) = content.split_once([' ', '\t'])?;
    let second = rest.trim_start_matches([' ', '\t']);
    let has_if = second
        .get(..2)
        .is_some_and(|word| word.eq_ignore_ascii_case("if"));

    (first.eq_ignore_ascii_case("else") && has_if).then(|| content.len() - second.len() + 2)
}

/// A flow keyword where the DLL doesn't read flow control: the preamble (`None`)
/// or a section that isn't a command list (`ParseCommandList` only runs on those).
/// Unknown sections are left to XM101.
pub fn is_misplaced_flow(section: Option<&SectionModel>, line: &LineModel, text: &str) -> bool {
    let outside = match section {
        None => true,
        Some(section) => section
            .spec
            .is_some_and(|spec| spec.kind != SectionKind::CommandList),
    };
    outside && flow_keyword(line, text).is_some()
}

/// Lines whose value the DLL parses as an expression (`CommandListExpression::parse`).
pub fn is_expression_line(line: Option<&LineModel>, text: &str) -> bool {
    let Some(line) = line else {
        return false;
    };
    let content = line.scanned.content.slice(text).to_lowercase();

    starts_with_keyword(&content, &["if", "elif", "else if"])
        || starts_with_variable(&content)
        || content.starts_with("local ")
}

/// `^(if|elif|else if)\s`
pub fn starts_with_keyword(content: &str, keywords: &[&str]) -> bool {
    keywords.iter().any(|keyword| {
        content
            .strip_prefix(keyword)
            .is_some_and(|rest| rest.starts_with(char::is_whitespace))
    })
}

/// `^(local\s+)?\$`
pub fn starts_with_variable(content: &str) -> bool {
    let rest = match content.strip_prefix("local") {
        Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start(),
        _ => content,
    };
    rest.starts_with('$')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expression_prefixes() {
        assert!(starts_with_keyword("if $a == 1", &["if"]));
        assert!(starts_with_keyword("else if x", &["if", "elif", "else if"]));
        assert!(!starts_with_keyword("iffy = 1", &["if"]));
        assert!(starts_with_variable("$a = 1"));
        assert!(starts_with_variable("local $a = 1"));
        assert!(!starts_with_variable("local a = 1"));
    }

    #[test]
    fn elif_is_named_as_it_is_written() {
        assert_eq!(written_keyword(FlowKeyword::Elif, "Else If $a"), "Else If");
        assert_eq!(
            written_keyword(FlowKeyword::Elif, "else \tif $a"),
            "else \tif"
        );
        assert_eq!(written_keyword(FlowKeyword::Elif, "elif $a"), "elif");
        assert_eq!(written_keyword(FlowKeyword::Else, "else"), "else");
    }
}
