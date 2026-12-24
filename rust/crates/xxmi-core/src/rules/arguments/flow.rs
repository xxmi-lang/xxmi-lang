//! A flow keyword without its condition, or with text it doesn't take:
//! `ParseCommandListFlowControl` reads neither as flow control.

use crate::rules::Finding;
use crate::scan::Span;

const WITH_CONDITION: [&str; 3] = ["if", "elif", "else if"];
const ON_THEIR_OWN: [&str; 2] = ["else", "endif"];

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
