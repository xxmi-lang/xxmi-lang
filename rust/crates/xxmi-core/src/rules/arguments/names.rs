//! Functions and `->member`s that the DLL doesn't have:
//! it takes only the names in its tables (`function_tokens`, `ParseTargetMember`).

use crate::lookup::eq_caseless;
use crate::model::UsageKind;
use crate::rules::{Finding, RuleContext, replace_fix};
use crate::scan::Span;
use crate::suggest::did_you_mean;

/// `ResourceFilterTarget::ParseTargetMember`; the spec lists the members of resources only.
const FILTER_MEMBERS: [&str; 2] = ["format", "confidence"];

/// Every unknown name that the file reads, in document order.
pub fn unknown(context: &RuleContext) -> Vec<Finding> {
    let functions = context.lookup.spec().functions.iter();
    let functions: Vec<&str> = functions.map(|f| f.name.as_str()).collect();
    let members = member_names(context);

    let usages = context.file.usages.iter();
    let unknown = usages.filter_map(|usage| match usage.kind {
        UsageKind::Function => unknown_name(&usage.text, usage.span, "function", &functions),
        UsageKind::Member => unknown_name(&usage.text, usage.span, "member", &members),
        UsageKind::FilterMember => {
            unknown_name(&usage.text, usage.span, "filter member", &FILTER_MEMBERS)
        }
        _ => None,
    });
    unknown.collect()
}

/// The unknown member at `span`, which the line sets.
pub fn unknown_member(context: &RuleContext, name: &str, span: Span) -> Option<Finding> {
    unknown_name(name, span, "member", &member_names(context))
}

/// The member of a filter that the line sets as `target`:
/// `parse_resource_filter_copy_operation` only takes the filter itself there.
pub fn assigned_filter_member(target: &str, name: &str, span: Span) -> Finding {
    unknown_name(name, span, "filter member", &FILTER_MEMBERS)
        .unwrap_or_else(|| Finding::new(span, format!("`{target}` can only be read, not set")))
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
