//! Functions and `->member`s that the DLL doesn't have:
//! it takes only the names in its tables (`function_tokens`, `ParseTargetMember`).

use crate::lookup::eq_caseless;
use crate::model::{Usage, UsageKind};
use crate::rules::{Finding, RuleContext, replace_fix};
use crate::scan::Span;
use crate::suggest::did_you_mean;

const FILTER_PREFIX: &str = "filter";

/// What can stand between two operands of an expression.
const OPERATORS: [char; 14] = [
    '=', '(', ')', ',', '+', '*', '/', '%', '&', '|', '^', '<', '>', '!',
];

/// Every unknown name that the file reads, in document order.
pub fn unknown(context: &RuleContext) -> Vec<Finding> {
    let functions = context.lookup.spec().functions.iter();
    let functions: Vec<&str> = functions.map(|f| f.name.as_str()).collect();
    let members = member_names(context);

    let usages = context.file.usages.iter();
    let unknown = usages.filter_map(|usage| match usage.kind {
        UsageKind::Function => unknown_name(&usage.text, usage.span, "function", &functions),
        UsageKind::Member if !is_of_filter(context, usage) => {
            unknown_name(&usage.text, usage.span, "member", &members)
        }
        _ => None,
    });
    unknown.collect()
}

/// The unknown member at `span`, which the line sets.
pub fn unknown_member(context: &RuleContext, name: &str, span: Span) -> Option<Finding> {
    unknown_name(name, span, "member", &member_names(context))
}

fn member_names(context: &RuleContext) -> Vec<&'static str> {
    let members = context.lookup.spec().resource_members.iter();
    members.map(|m| m.name.as_str()).collect()
}

fn unknown_name(written: &str, span: Span, what: &str, names: &[&'static str]) -> Option<Finding> {
    // A spec without the table says nothing about its names.
    if names.is_empty() || names.iter().any(|name| eq_caseless(name, written)) {
        return None;
    }

    let suggestion = did_you_mean(written, names.iter().copied());
    let message = format!("The DLL has no {what} `{written}`.{suggestion}");
    Some(Finding {
        fix: replace_fix(span, written, names, ""),
        ..Finding::new(span, message)
    })
}

/// The spec doesn't list the members of a filter (`FilterA->confidence`).
fn is_of_filter(context: &RuleContext, usage: &Usage) -> bool {
    let before = &context.text[..usage.span.start];
    let line = before.rsplit('\n').next().unwrap_or(before);
    let object = line.trim_end().trim_end_matches("->");
    let object = object.rsplit(OPERATORS).next().unwrap_or(object);

    // A name can have spaces in it.
    let mut words = object.split_whitespace();
    words.any(|word| {
        let name = word.trim_start_matches('@');
        super::has_prefix(name, FILTER_PREFIX)
    })
}
