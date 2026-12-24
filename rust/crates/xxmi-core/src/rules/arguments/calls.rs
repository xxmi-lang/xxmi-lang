//! Calls of a function or a `->member(…)`, and the value of an assigned member.
//!
//! The tree has no calls below a syntax error, so they are found in the text.

use std::collections::HashMap;

use super::list::{ArgumentList, BlankEffect, Place};
use super::options::Options;
use super::{Line, has_prefix, members, names, whole};
use crate::diagnostic::Severity;
use crate::rules::Finding;
use crate::scan::Span;
use crate::spec::{ArgumentKind, ArgumentSyntax, SpecResourceMember};

/// `sin(…)` and the like came with XXMI: 3DMigoto rejects the name before it reads the argument.
const FUNCTION_CRASH: &str = "XXMI before 1.1.0";

/// Real mods nest two calls. Each level reads its arguments again,
/// so without a limit a long line of nested calls takes minutes.
const MAX_NESTED_CALLS: usize = 32;

struct Call<'a> {
    name: &'a str,
    is_member: bool,
    /// `None` without parentheses, or with a space before them.
    arguments: Option<Span>,
    span: Span,
}

impl Call<'_> {
    fn name_span(&self) -> Span {
        Span {
            end: self.span.start + self.name.len(),
            ..self.span
        }
    }
}

/// Mistakes in the calls between `code.start` and `code.end`.
pub fn findings(line: &mut Line, code: Span) -> Vec<Finding> {
    let calls = calls(code, line.text());
    if let Some(call) = first_beyond_limit(&calls) {
        // XM001 and XM109 report a syntax error only on a line without a finding.
        return if line.has_issue {
            Vec::new()
        } else {
            vec![too_deep(call)]
        };
    }

    let mut findings = Vec::new();
    for call in calls {
        if call.is_member {
            findings.extend(check_member(line, &call));
        } else {
            findings.extend(check_function(line, &call));
        }
    }
    findings
}

/// The first call that stands inside `MAX_NESTED_CALLS` others.
fn first_beyond_limit<'a, 'b>(calls: &'b [Call<'a>]) -> Option<&'b Call<'a>> {
    let mut open_ends: Vec<usize> = Vec::new();

    calls.iter().find(|call| {
        while open_ends.last().is_some_and(|end| *end <= call.span.start) {
            open_ends.pop();
        }
        open_ends.push(call.span.end);
        open_ends.len() > MAX_NESTED_CALLS
    })
}

fn too_deep(call: &Call) -> Finding {
    let message = format!(
        "More than {MAX_NESTED_CALLS} calls are nested here: the functions, members and pool indexes on this line aren't checked"
    );
    Finding {
        severity: Some(Severity::Warning),
        ..Finding::new(call.name_span(), message)
    }
}

/// What a member takes when a line sets it (`vb0->elementformat(…) = R32_FLOAT`).
pub fn assigned_member(line: &mut Line, key: Span) -> Vec<Finding> {
    let text = line.text();
    // A member inside an index is read, not set.
    let Some(arrow) = members::outer_arrow(key.slice(text)) else {
        return Vec::new();
    };
    let member = Span {
        start: key.start + arrow,
        ..key
    };
    let Some(call) = calls(member, text).into_iter().find(|call| call.is_member) else {
        return Vec::new();
    };

    if has_prefix(line.name.trim_start_matches('@'), "filter") {
        return vec![names::assigned_filter_member(
            &line.name,
            call.name,
            call.name_span(),
        )];
    }

    let arguments = members(line, call.name).find_map(|member| member.value.as_ref());
    let Some(arguments) = arguments else {
        let unknown = names::unknown_member(line.context, call.name, call.name_span());
        return unknown.into_iter().collect();
    };

    line.name = format!("->{}", call.name);
    let options = Options::new(None, arguments, line.context.lookup);
    whole::findings(line, arguments, &options)
}

fn members(line: &Line, name: &str) -> impl Iterator<Item = &'static SpecResourceMember> {
    let members = &line.context.lookup.spec().resource_members;
    members
        .iter()
        .filter(move |m| m.name.eq_ignore_ascii_case(name))
}

/// A slot and a resource can have members of the same name: one that takes the call is enough.
fn check_member(line: &mut Line, call: &Call) -> Vec<Finding> {
    let mut findings = Vec::new();
    let candidates: Vec<_> = members(line, call.name).collect();

    for member in candidates {
        let places = member.args.iter().map(|arg| member_place(arg)).collect();
        findings = check_call(line, call, places, BlankEffect::Rejected);
        if findings.is_empty() {
            break;
        }
    }
    findings
}

fn check_function(line: &mut Line, call: &Call) -> Vec<Finding> {
    let mut functions = line.context.lookup.spec().functions.iter();
    let Some(function) = functions.find(|f| f.name.eq_ignore_ascii_case(call.name)) else {
        return Vec::new();
    };

    if call.arguments.is_none() {
        let message = format!("`{}` takes its `(` without a space before it", call.name);
        return vec![Finding::new(call.span, message)];
    }

    let Some(kinds) = &function.args else {
        return Vec::new();
    };
    let places = kinds.iter().map(|kind| Place::from(*kind)).collect();
    check_call(line, call, places, BlankEffect::Crash(FUNCTION_CRASH))
}

fn check_call(
    line: &mut Line,
    call: &Call,
    places: Vec<Place>,
    blank_effect: BlankEffect,
) -> Vec<Finding> {
    // The grammar takes any words for the arguments of a member that has a text among them.
    let has_text = places.iter().any(|place| place.kind.is_none());
    let list = ArgumentList {
        name: call.name,
        syntax: ArgumentSyntax::OuterCommas,
        places,
        value: call.arguments.unwrap_or(Span {
            start: call.span.end,
            end: call.span.end,
        }),
        blank_effect,
        checks_kinds: line.has_issue || has_text,
    };

    let mut findings = list.findings(&mut line.reader());
    for finding in &mut findings {
        // Empty parentheses are nothing to point at.
        if finding.span.start == finding.span.end {
            finding.span = call.span;
        }
    }
    findings
}

/// The place of a member's argument, by its `MemberArg::Type` in the DLL.
fn member_place(arg: &str) -> Place {
    let noun = match arg {
        "unsigned" | "signed" | "float" => return ArgumentKind::Expression.into(),
        "string" => "a name",
        "filter" => "a filter",
        "hash" => "a hash",
        _ => "a resource",
    };
    Place { kind: None, noun }
}

/// Every `name(…)` and `->member` in the code, also one inside the arguments of another.
fn calls(code: Span, text: &str) -> Vec<Call<'_>> {
    let written = code.slice(text);
    let closing = closing_parentheses(written);
    let mut found = Vec::new();
    let mut at = 0;

    while let Some(offset) = written[at..].find(|c| is_word(c) || c == '"') {
        let start = at + offset;
        if written[start..].starts_with('"') {
            at = written[start + 1..]
                .find('"')
                .map_or(written.len(), |i| start + i + 2);
            continue;
        }

        let end = written[start..]
            .find(|c| !is_word(c))
            .map_or(written.len(), |i| start + i);
        found.extend(call_at(written, start, end, &closing, code.start));
        at = end;
    }
    found
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The call that the word between `start` and `end` names; `base` is where `written` starts.
fn call_at<'a>(
    written: &'a str,
    start: usize,
    end: usize,
    closing: &HashMap<usize, usize>,
    base: usize,
) -> Option<Call<'a>> {
    let (before, after) = (&written[..start], &written[end..]);
    let is_member = before.trim_end().ends_with("->");
    // A part of a name such as `$sin` or `Resource\sin` is no call.
    let is_name_part = before.ends_with(['$', '\\', '.', '-']);
    let is_spaced = after.trim_start().starts_with('(');
    if !is_member && (is_name_part || !is_spaced) {
        return None;
    }

    let is_called = after.starts_with('(');
    let close = closing.get(&end).copied();
    // A call that isn't closed is a syntax error.
    if is_called && close.is_none() {
        return None;
    }

    Some(Call {
        name: &written[start..end],
        is_member,
        arguments: close.map(|close| Span {
            start: base + end + 1,
            end: base + close,
        }),
        span: Span {
            start: base + start,
            end: base + close.map_or(end, |close| close + 1),
        },
    })
}

/// Where each `(` outside quotes is closed, if it is.
fn closing_parentheses(written: &str) -> HashMap<usize, usize> {
    let mut closing = HashMap::new();
    let mut open = Vec::new();
    let mut is_quoted = false;

    for (at, c) in written.char_indices() {
        match c {
            '"' => is_quoted = !is_quoted,
            '(' if !is_quoted => open.push(at),
            ')' if !is_quoted => {
                closing.extend(open.pop().map(|start| (start, at)));
            }
            _ => {}
        }
    }
    closing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<String> {
        let code = Span {
            start: 0,
            end: text.len(),
        };
        let describe = |call: Call| {
            let arguments = call.arguments.map_or("none", |span| span.slice(text));
            format!("{}:{arguments}", call.name)
        };
        calls(code, text).into_iter().map(describe).collect()
    }

    #[test]
    fn calls_are_found_inside_each_other() {
        assert_eq!(
            found("sin(ResourceA->region(0, (1))) + cos()"),
            ["sin:ResourceA->region(0, (1))", "region:0, (1)", "cos:"]
        );
    }

    #[test]
    fn names_and_text_hold_no_calls() {
        assert!(found("$sin(1) + (2) \"sin(1)\" + Resource\\sin(1)").is_empty());
        assert!(found("sin(1").is_empty());
    }

    #[test]
    fn a_space_before_the_parentheses_leaves_no_arguments() {
        assert_eq!(found("sin (1)"), ["sin:none"]);
    }

    #[test]
    fn an_extra_parenthesis_closes_nothing() {
        assert_eq!(found(") + sin(1)) + cos(2"), ["sin:1"]);
    }

    #[test]
    fn only_calls_inside_each_other_count_as_nested() {
        let is_beyond_limit = |text: &str| {
            let code = Span {
                start: 0,
                end: text.len(),
            };
            first_beyond_limit(&calls(code, text)).is_some()
        };
        let nested = |count: usize| format!("{}1{}", "sin(".repeat(count), ")".repeat(count));

        assert!(!is_beyond_limit(&nested(MAX_NESTED_CALLS)));
        assert!(is_beyond_limit(&nested(MAX_NESTED_CALLS + 1)));
        assert!(!is_beyond_limit(&"sin(cos(1)) + ".repeat(MAX_NESTED_CALLS)));
        assert!(!is_beyond_limit(&"(".repeat(MAX_NESTED_CALLS * 2)));
    }

    #[test]
    fn a_member_needs_no_parentheses() {
        assert_eq!(found("ResourceA->size + 1"), ["size:none"]);
    }
}
