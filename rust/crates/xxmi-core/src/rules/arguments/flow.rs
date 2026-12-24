//! A flow keyword that `ParseCommandListFlowControl` doesn't read as one:
//! without its condition, with text it doesn't take or with the wrong blanks.

use crate::rules::Finding;
use crate::rules::keywords::{FlowKeyword, written_keyword};
use crate::scan::Span;

const WITH_CONDITION: [&str; 3] = ["if", "elif", "else if"];
const ON_THEIR_OWN: [&str; 2] = ["else", "endif"];

/// A tab after the keyword, or a tab or more than one space inside `else if`.
pub fn wrong_blanks(keyword: FlowKeyword, content: Span, text: &str) -> Option<Finding> {
    if !matches!(keyword, FlowKeyword::If | FlowKeyword::Elif) {
        return None;
    }

    let line = content.slice(text);
    let written = written_keyword(keyword, line);
    let has_blank = written.contains([' ', '\t']);

    let problem = if has_blank && !written.eq_ignore_ascii_case("else if") {
        "`else if` needs exactly one space between its words".to_string()
    } else if !line[written.len()..].starts_with(' ') {
        format!("`{}` needs a space after it", written.to_lowercase())
    } else {
        return None;
    };

    let start = Span {
        start: content.start,
        end: content.start + written.len(),
    };
    Some(Finding::new(start, problem))
}

pub fn finding(content: Span, text: &str) -> Option<Finding> {
    let written = content.slice(text);
    if let Some(keyword) = WITH_CONDITION
        .iter()
        .find(|k| k.eq_ignore_ascii_case(written))
    {
        return Some(Finding::new(
            content,
            format!("`{keyword}` needs a condition"),
        ));
    }

    let (keyword, rest) = written.split_once([' ', '\t'])?;
    let is_alone = ON_THEIR_OWN.iter().any(|k| k.eq_ignore_ascii_case(keyword));
    is_alone.then(|| {
        let rest = rest.trim_start();
        let extra = Span {
            start: content.end - rest.len(),
            end: content.end,
        };
        let message = format!(
            "`{}` takes nothing after it, got `{rest}`",
            keyword.to_lowercase()
        );
        Finding::new(extra, message)
    })
}
