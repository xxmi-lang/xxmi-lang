//! Calls of a function or a `->member(…)`, and the value of an assigned member.
//!
//! The tree has no calls below a syntax error, so they are found in the text.

use super::Line;
use super::list::{ArgumentList, BlankEffect, Place};
use super::names;
use super::options::Options;
use super::whole;
use crate::rules::Finding;
use crate::scan::Span;
use crate::spec::{ArgumentKind, ArgumentSyntax, SpecResourceMember};

/// `sin(…)` and the like came with XXMI: 3DMigoto rejects the name before it reads the argument.
const FUNCTION_CRASH: &str = "XXMI before 1.1.0";

struct Call<'a> {
    name: &'a str,
    is_member: bool,
    /// `None` without parentheses, or with a space before them.
    arguments: Option<Span>,
    span: Span,
}

/// Mistakes in the calls between `code.start` and `code.end`.
pub fn findings(line: &mut Line, code: Span) -> Vec<Finding> {
    let mut findings = Vec::new();
    for call in calls(code, line.text()) {
        if call.is_member {
            findings.extend(check_member(line, &call));
        } else {
            findings.extend(check_function(line, &call));
        }
    }
    findings
}

/// What a member takes when a line sets it (`vb0->elementformat(…) = R32_FLOAT`).
pub fn assigned_member(line: &mut Line, key: Span) -> Vec<Finding> {
    let text = line.text();
    let Some(call) = calls(key, text).into_iter().find(|call| call.is_member) else {
        return Vec::new();
    };
    let arguments = members(line, call.name).find_map(|member| member.value.as_ref());
    let Some(arguments) = arguments else {
        let name = Span {
            end: call.span.start + call.name.len(),
            ..call.span
        };
        let unknown = names::unknown_member(line.context, call.name, name);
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
        found.extend(call_at(written, start, end, code.start));
        at = end;
    }
    found
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The call that the word between `start` and `end` names; `base` is where `written` starts.
fn call_at(written: &str, start: usize, end: usize, base: usize) -> Option<Call<'_>> {
    let (before, after) = (&written[..start], &written[end..]);
    let is_member = before.trim_end().ends_with("->");
    // A part of a name such as `$sin` or `Resource\sin` is no call.
    let is_name_part = before.ends_with(['$', '\\', '.', '-']);
    let is_spaced = after.trim_start().starts_with('(');
    if !is_member && (is_name_part || !is_spaced) {
        return None;
    }

    let is_called = after.starts_with('(');
    let arguments = is_called.then(|| arguments_at(written, end)).flatten();
    // A call that isn't closed is a syntax error.
    if is_called && arguments.is_none() {
        return None;
    }

    let close = arguments.map_or(end, |(_, close)| close + 1);
    Some(Call {
        name: &written[start..end],
        is_member,
        arguments: arguments.map(|(from, to)| Span {
            start: base + from,
            end: base + to,
        }),
        span: Span {
            start: base + start,
            end: base + close,
        },
    })
}

/// The range inside the parentheses that open at `open`.
fn arguments_at(written: &str, open: usize) -> Option<(usize, usize)> {
    let mut depth = 0;
    let mut is_quoted = false;

    for (offset, c) in written[open..].char_indices() {
        match c {
            '"' => is_quoted = !is_quoted,
            '(' if !is_quoted => depth += 1,
            ')' if !is_quoted => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some((open + 1, open + offset));
        }
    }
    None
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
    fn a_member_needs_no_parentheses() {
        assert_eq!(found("ResourceA->size + 1"), ["size:none"]);
    }
}
