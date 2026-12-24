//! Values made of options and one argument in no fixed order:
//! `clear`, `dump`, `analyse_options` and what is assigned to a resource, filter or command list.

use super::Line;
use super::members;
use super::options::Options;
use super::split::{at_outer_commas, at_spaces, is_blank, words};
use super::targets;
use crate::diagnostic::Severity;
use crate::rules::Finding;
use crate::scan::Span;
use crate::spec::{ArgumentKind, SpecArguments};

/// `ParseClearView`: every word has to be read, and only a single space separates them.
pub fn spaced(line: &mut Line, arguments: &SpecArguments, options: &Options) -> Vec<Finding> {
    let limit = count_of(&arguments.kinds, ArgumentKind::Number);
    let mut targets = 0;
    let mut numbers = 0;
    let mut findings = Vec::new();

    for word in at_spaces(line.value, line.text()) {
        let written = word.slice(line.text());
        if is_blank(word) {
            let problem = "the DLL rejects two spaces in a row";
            return vec![line.report(format!("`{}`: {problem}", line.name))];
        }
        if options.has(written) {
            continue;
        }
        if line.fits(ArgumentKind::Number, written) {
            numbers += 1;
        } else if line.fits(ArgumentKind::Target, written) {
            targets += 1;
            findings.extend(members::ignored(&line.name, word, line.text()));
        } else {
            return vec![unknown_word(line, word, limit, options)];
        }
    }

    let required = &arguments.kinds[..arguments.required.unwrap_or(arguments.kinds.len())];
    let wanted_targets = count_of(required, ArgumentKind::Target);
    if targets != wanted_targets {
        findings.push(line.report(format!(
            "`{}` takes {wanted_targets} resource or slot, got {targets}",
            line.name
        )));
    }
    if numbers > limit {
        findings.push(line.report(format!(
            "`{}` takes up to {limit} numbers, got {numbers}",
            line.name
        )));
    }
    findings
}

fn count_of(kinds: &[ArgumentKind], wanted: ArgumentKind) -> usize {
    kinds.iter().filter(|kind| **kind == wanted).count()
}

fn unknown_word(line: &Line, word: Span, limit: usize, options: &Options) -> Finding {
    let written = word.slice(line.text());
    let separator = match written {
        w if w.contains(',') => Some("commas"),
        w if w.contains('\t') => Some("tabs"),
        _ => None,
    };

    let message = match separator {
        Some(separator) => format!(
            "`{}` takes its arguments between single spaces, not {separator}",
            line.name
        ),
        None => format!(
            "`{}` takes a resource or slot, up to {limit} plain numbers and the options {}; got `{written}`",
            line.name,
            options.list("and")
        ),
    };
    Finding::new(word, message)
}

/// `parse_enum_option_string`: the first word that is no option is the argument,
/// and the DLL only warns about the others.
pub fn after_options(
    line: &mut Line,
    arguments: &SpecArguments,
    options: &Options,
) -> Vec<Finding> {
    let text = line.text();
    let mut others = at_spaces(line.value, text)
        .into_iter()
        .filter(|word| !is_blank(*word) && !options.has(word.slice(text)));

    let mut findings = Vec::new();
    if !arguments.kinds.is_empty() {
        let Some(target) = others.next() else {
            return vec![line.report(format!("`{}` needs a resource or slot", line.name))];
        };
        if !line.fits(ArgumentKind::Target, target.slice(text)) {
            return vec![not_a_target(line, target, options)];
        }
        findings.extend(members::ignored(&line.name, target, text));
    }

    findings.extend(others.map(|word| ignored(word, text, options)));
    findings
}

/// What stands where the DLL looks for the resource; it can be an option with a typo.
fn not_a_target(line: &Line, word: Span, options: &Options) -> Finding {
    let written = word.slice(line.text());
    Finding {
        fix: options.fix(word, written),
        ..Finding::new(
            word,
            format!(
                "`{}` takes a resource or slot, got `{written}`.{}",
                line.name,
                options.suggestion(written)
            ),
        )
    }
}

fn ignored(word: Span, text: &str, options: &Options) -> Finding {
    let written = word.slice(text);
    Finding {
        fix: options.fix(word, written),
        severity: Some(Severity::Warning),
        ..Finding::new(
            word,
            format!(
                "The DLL ignores `{written}`: it isn't an option.{}",
                options.suggestion(written)
            ),
        )
    }
}

/// `parse_resource_copy_target_source` and its twin for filters:
/// the first word that names a source counts, wherever it stands.
pub fn assigned(line: &mut Line, arguments: &SpecArguments, options: &Options) -> Vec<Finding> {
    let text = line.text();
    let (read, unread) = at_first_comma(line.value, text);
    let written = words(read, text);
    let others: Vec<Span> = written
        .iter()
        .copied()
        .filter(|word| !options.has(word.slice(text)))
        .collect();

    let source = source_index(line, arguments, &others);
    // An unknown word needs a space after it.
    let is_unknown = |(index, word): (usize, &Span)| {
        Some(index) != source && unread.is_some_and(|rest| rest.start == word.end)
    };
    if unread.is_some() && source.is_none() || others.iter().enumerate().any(is_unknown) {
        return vec![line.report(format!(
            "`{}` takes words between spaces, not commas",
            line.name
        ))];
    }
    let Some(source) = source else {
        return vec![no_source(line, arguments, &others, options)];
    };
    if let Some(found) = needs_reference(line, arguments, &written) {
        return vec![found];
    }

    let mut findings = Vec::new();
    for (index, word) in others.into_iter().enumerate() {
        if index != source {
            findings.push(ignored(word, text, options));
        } else if !is_source(line, arguments, word) {
            findings.extend(members::ignored(&line.name, word, text));
        }
    }
    findings.extend(unread.map(|rest| ignored_rest(line, rest)));
    findings
}

/// The DLL's reader ends at a comma: what it reads, then the rest from the comma on.
fn at_first_comma(value: Span, text: &str) -> (Span, Option<Span>) {
    let read = at_outer_commas(value, text)[0];
    let unread = value.slice(text)[read.end - value.start..]
        .find(',')
        .map(|offset| Span {
            start: read.end + offset,
            end: value.end,
        });
    (read, unread)
}

fn ignored_rest(line: &Line, rest: Span) -> Finding {
    Finding {
        severity: Some(Severity::Warning),
        ..Finding::new(
            rest,
            format!(
                "The DLL ignores `{}`: `{}` takes words between spaces, not commas",
                rest.slice(line.text()),
                line.name
            ),
        )
    }
}

/// The first word that names a source; one whose `->member` the DLL ignores counts too.
fn source_index(line: &mut Line, arguments: &SpecArguments, words: &[Span]) -> Option<usize> {
    let text = line.text();
    let takes_target = arguments.kinds.contains(&ArgumentKind::Target);
    words.iter().position(|word| {
        is_source(line, arguments, *word)
            || takes_target && line.fits(ArgumentKind::Target, word.slice(text))
    })
}

fn is_source(line: &mut Line, arguments: &SpecArguments, word: Span) -> bool {
    let written = word.slice(line.text());
    let takes_target = arguments.kinds.contains(&ArgumentKind::Target);
    if takes_target && targets::is_impossible(written) {
        return false;
    }
    line.takes(written) && line.wrong_section(arguments, word).is_none()
}

fn no_source(
    line: &Line,
    arguments: &SpecArguments,
    others: &[Span],
    options: &Options,
) -> Finding {
    let wanted = line.wanted(arguments);
    let Some(word) = others.first() else {
        return line.report(format!("`{}` needs {wanted} to copy from", line.name));
    };

    let written = word.slice(line.text());
    Finding {
        fix: options.fix(*word, written),
        ..Finding::new(
            *word,
            format!(
                "`{}` takes {wanted}, got `{written}`.{}",
                line.name,
                options.suggestion(written)
            ),
        )
    }
}

/// An option the DLL takes only next to a reference (`FilterA = copy FilterB`).
fn needs_reference(line: &Line, arguments: &SpecArguments, written: &[Span]) -> Option<Finding> {
    let text = line.text();
    let is_one_of = |names: &[String], word: &Span| {
        names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(word.slice(text)))
    };

    let references = ["ref".to_string(), "reference".to_string()];
    if written.iter().any(|word| is_one_of(&references, word)) {
        return None;
    }
    let word = written
        .iter()
        .find(|word| is_one_of(&arguments.only_with_ref, word))?;
    Some(Finding::new(
        *word,
        format!(
            "`{}` can't be set with `{}`: the DLL only takes a reference here",
            line.name,
            word.slice(text)
        ),
    ))
}

/// `parse_enum_option_string_prefix`: options, then one name.
pub fn after_prefix(line: &mut Line, arguments: &SpecArguments, options: &Options) -> Vec<Finding> {
    let text = line.text();
    let name = at_spaces(line.value, text)
        .into_iter()
        .find(|word| !is_blank(*word) && !options.has(word.slice(text)));

    let wanted = line.wanted(arguments);
    let Some(name) = name else {
        return vec![line.report(format!("`{}` needs {wanted} to copy from", line.name))];
    };
    let rest = Span {
        start: name.start,
        end: line.value.end,
    };
    line.wrong_section(arguments, rest).into_iter().collect()
}
