//! XM108: a command, function or `->member` whose arguments the DLL doesn't take,
//! by the arguments the spec lists for it.

mod calls;
mod flow;
mod kinds;
mod list;
mod members;
mod names;
mod options;
mod pools;
mod split;
mod targets;
mod whole;
mod words;

use super::empty_group::CRASHING_VERSIONS;
use super::inline_comment::before_semicolon;
use super::keywords::flow_keyword;
use super::syntax::is_on_line;
use super::{Finding, RuleContext, key_lists};
use crate::model::{LineModel, SectionModel};
use crate::scan::Span;
use crate::spec::{
    ArgumentKind, ArgumentSyntax, CommandKind, SectionKind, SpecArguments, SpecCommand,
};
use kinds::{Probe, describe};
use list::{ArgumentList, BlankEffect, Reader};
use options::Options;

pub fn check(context: &RuleContext) -> Vec<Finding> {
    let findings = context.argument_findings().iter();
    findings.map(|(_, finding)| finding.clone()).collect()
}

/// Whether this rule explains what is wrong with the line.
pub(super) fn explains(context: &RuleContext, line: u32) -> bool {
    let findings = context.argument_findings();
    findings.binary_search_by_key(&line, |(at, _)| *at).is_ok()
}

/// The findings with their line numbers, in document order.
pub(super) fn file_findings(context: &RuleContext) -> Vec<(u32, Finding)> {
    let mut probe = Probe::new(context.keep_going);
    let from_tree = tree_findings(context);
    let mut findings = Vec::new();
    for (index, section) in context.file.sections.iter().enumerate() {
        for line in &section.lines {
            if !(context.keep_going)() {
                return findings;
            }
            let mut found = line_findings(context, index, line, &mut probe);
            if found.is_empty() && !has_issue(section, line) {
                let start = line.scanned.content.start;
                let next = from_tree.partition_point(|found| found.span.start < start);
                let on_line = from_tree[next..]
                    .iter()
                    .take_while(|found| is_on_line(found, line));
                found.extend(on_line.cloned());
            }
            findings.extend(
                found
                    .into_iter()
                    .map(|finding| (line.scanned.line, finding)),
            );
        }
    }
    findings
}

/// What the tree shows without splitting a line into arguments, in document order.
fn tree_findings(context: &RuleContext) -> Vec<Finding> {
    let mut findings = names::unknown(context);
    findings.extend(pools::wrong_indexes(context));
    findings.sort_by_key(|finding| finding.span.start);
    findings
}

fn has_issue(section: &SectionModel, line: &LineModel) -> bool {
    let issues = &section.issues;
    issues
        .binary_search_by_key(&line.scanned.line, |issue| issue.line)
        .is_ok()
}

/// A line whose arguments are checked.
struct Line<'a, 'p> {
    context: &'a RuleContext<'a>,
    /// The index of its section in the file.
    section: usize,
    /// The command or key as messages name it.
    name: String,
    value: Span,
    has_issue: bool,
    probe: &'a mut Probe<'p>,
}

impl<'a, 'p> Line<'a, 'p> {
    fn text(&self) -> &'a str {
        self.context.text
    }

    fn report(&self, message: String) -> Finding {
        Finding::new(self.value, message)
    }

    fn fits(&mut self, kind: ArgumentKind, written: &str) -> bool {
        self.probe.fits(kind, written, self.context.lookup)
    }

    /// Whether the grammar reads `source` alone after the key.
    fn takes(&mut self, source: &str) -> bool {
        self.probe.accepts(&format!("{} = ", self.name), source, "")
    }

    /// Whether an argument can be of the wrong kind:
    /// the grammar has checked a line without an issue, apart from the targets it takes in excess.
    fn needs_kind_check(&self) -> bool {
        let text = self.text();
        let arguments = split::at_outer_commas(self.value, text);
        self.has_issue
            || arguments
                .iter()
                .any(|argument| targets::is_impossible(argument.slice(text)))
    }

    fn reader(&mut self) -> Reader<'_, 'p> {
        Reader {
            context: self.context,
            section: self.section,
            text: self.context.text,
            lookup: self.context.lookup,
            probe: self.probe,
        }
    }

    /// The one argument of a command, as a message names it.
    fn wanted(&self, arguments: &SpecArguments) -> String {
        let is_section = arguments.kinds.first() == Some(&ArgumentKind::Section);
        if !is_section {
            return arguments
                .kinds
                .first()
                .map_or("", |kind| describe(*kind))
                .to_string();
        }

        let (nulls, prefixes): (Vec<&str>, Vec<&str>) = arguments
            .sections
            .iter()
            .map(String::as_str)
            .partition(|section| *section == "null");
        let or_null = if nulls.is_empty() { "" } else { " or `null`" };
        format!("a {} section{or_null}", prefixes.join(" or "))
    }
}

fn line_findings(
    context: &RuleContext,
    index: usize,
    line: &LineModel,
    probe: &mut Probe,
) -> Vec<Finding> {
    let section = &context.file.sections[index];
    let is_command_list = section.spec.map(|s| s.kind) == Some(SectionKind::CommandList);
    if !is_command_list && !is_key_condition(context, section, line) {
        return Vec::new();
    }

    // XM115 reports the `;`.
    let content = before_semicolon(line.scanned.content, context.text);
    let flow = flow_keyword(line, context.text);
    let value = line
        .scanned
        .value
        .filter(|_| flow.is_none())
        .unwrap_or(content);
    let mut checked = Line {
        context,
        section: index,
        name: written_name(line, context.text).to_string(),
        value: before_semicolon(value, context.text),
        has_issue: has_issue(section, line),
        probe,
    };

    // XM110 reports a key without a value.
    let is_setting = is_command_list && is_section_key(context, section, line);
    if is_setting || split::is_blank(checked.value) {
        return Vec::new();
    }
    if flow.is_some() || !is_command_list {
        let wrong_blanks = flow.and_then(|k| flow::wrong_blanks(k, content, context.text));
        let calls = calls::findings(&mut checked, content);
        return wrong_blanks.into_iter().chain(calls).collect();
    }
    if line.scanned.key.is_none() {
        let without_value = || bare_command(&checked, content);
        return flow::finding(content, context.text)
            .or_else(without_value)
            .map_or_else(Vec::new, |found| vec![found]);
    }
    if !checked.has_issue && has_glued_comment(line, context.text) {
        return Vec::new();
    }
    statement_findings(&mut checked, line, content)
}

/// Whether the line goes on after a `;` without a space before it: XM115 reports that one,
/// and in `draw = 3;0` it stands for a comma.
fn has_glued_comment(line: &LineModel, text: &str) -> bool {
    let before = line.comment.and_then(|start| text[..start].chars().last());
    before.is_some_and(|c| !matches!(c, ' ' | '\t'))
}

/// A command alone on its line: `ParseCommandListLine` only looks for one before a `=`.
fn bare_command(line: &Line, content: Span) -> Option<Finding> {
    let written = content.slice(line.text());
    let command = line.context.lookup.command(&written.to_lowercase())?;

    let is_alone = command.name.eq_ignore_ascii_case(written);
    is_alone.then(|| {
        let problem = format!("`{written}` needs a `=` and a value after it");
        Finding::new(content, problem)
    })
}

/// Mistakes on a line that sets something or runs a command.
fn statement_findings(line: &mut Line, model: &LineModel, content: Span) -> Vec<Finding> {
    let context = line.context;
    let command = model
        .command
        .as_deref()
        .and_then(|name| context.lookup.command(name));
    if let Some(command) = command
        && let Some(arguments) = &command.arguments
    {
        let findings = command_findings(line, command, arguments);
        // A section can have parentheses in its name.
        let takes_name = arguments.kinds.contains(&ArgumentKind::Section);
        if takes_name || !findings.is_empty() {
            return findings;
        }
        return calls::findings(line, content);
    }

    let mut findings = calls::findings(line, content);
    match model.scanned.key {
        Some(key) if key.slice(context.text).contains("->") => {
            findings.extend(calls::assigned_member(line, key));
        }
        Some(key) if command.is_none() && findings.is_empty() => {
            findings.extend(assignment_findings(line, key));
        }
        _ => {}
    }
    findings
}

fn command_findings(
    line: &mut Line,
    command: &'static SpecCommand,
    arguments: &'static SpecArguments,
) -> Vec<Finding> {
    let context = line.context;
    let written = line.value.slice(context.text);
    // The DLL looks for these before it reads most keys;
    // on a line it rejects, the grammar has found an issue.
    let is_command = |value: &SpecCommand| value.name.eq_ignore_ascii_case(written);
    if !line.has_issue && context.lookup.value_commands().any(is_command) {
        return Vec::new();
    }

    let options = Options::new(Some(command), arguments, context.lookup);
    match arguments.syntax {
        ArgumentSyntax::Commas | ArgumentSyntax::OuterCommas => {
            positional_findings(line, command, arguments, &options)
        }
        ArgumentSyntax::Spaces => words::spaced(line, arguments, &options),
        ArgumentSyntax::Options => words::after_options(line, arguments, &options),
        ArgumentSyntax::Words => words::assigned(line, arguments, &options),
        ArgumentSyntax::Prefixed if line.has_issue => {
            words::after_prefix(line, arguments, &options)
        }
        ArgumentSyntax::Prefixed => Vec::new(),
        ArgumentSyntax::Whole => whole::findings(line, arguments, &options),
    }
}

fn positional_findings(
    line: &mut Line,
    command: &SpecCommand,
    arguments: &SpecArguments,
    options: &Options,
) -> Vec<Finding> {
    let written = line.value.slice(line.text());
    if options.has(written) {
        return Vec::new();
    }
    let first = written.split([',', ' ', '\t']).next().unwrap_or_default();
    if options.has(first) {
        let message = format!(
            "`{}` takes `{first}` on its own, got `{written}`",
            line.name
        );
        return vec![line.report(message)];
    }

    let blank_effect = match command.kind {
        CommandKind::Draw => BlankEffect::Crash(CRASHING_VERSIONS),
        _ => BlankEffect::Rejected,
    };
    let list = ArgumentList {
        name: &command.name,
        syntax: arguments.syntax,
        places: arguments.kinds.iter().map(|kind| (*kind).into()).collect(),
        value: line.value,
        blank_effect,
        checks_kinds: line.needs_kind_check(),
    };
    list.findings(&mut line.reader())
}

/// What is set to a resource, slot or filter.
fn assignment_findings(line: &mut Line, key: Span) -> Vec<Finding> {
    let name = line.name.clone();
    // XM001 reports a line that starts with its `=`.
    if name.is_empty() {
        return Vec::new();
    }
    if let Some(problem) = targets::not_assignable(&name) {
        let start = key.end - name.len();
        return vec![Finding::new(Span { start, ..key }, problem)];
    }

    let is_filter = has_prefix(&name, "filter");
    if !(line.has_issue || is_filter || names_unusual_target(line)) {
        return Vec::new();
    }
    // Any other key is a variable, an ini param or one that XM102 reports.
    let is_target =
        is_filter || has_prefix(&name, "pool") || line.fits(ArgumentKind::Target, &name);
    if !is_target {
        return Vec::new();
    }

    let lookup = line.context.lookup;
    let target = if is_filter { "filter" } else { "resource" };
    let assignments = &lookup.spec().assignments;
    let Some(assignment) = assignments.iter().find(|a| a.target == target) else {
        return Vec::new();
    };

    let options = Options::new(None, &assignment.arguments, lookup);
    let findings = words::assigned(line, &assignment.arguments, &options);
    if is_filter || !findings.is_empty() {
        return findings;
    }
    let wrong_pool = targets::wrong_pool(line, &options);
    wrong_pool.into_iter().collect()
}

/// Whether the line has a target that the grammar takes and the DLL may not.
fn names_unusual_target(line: &Line) -> bool {
    let text = line.text();
    split::words(line.value, text).into_iter().any(|word| {
        let written = word.slice(text);
        targets::is_impossible(written) || targets::is_whole_pool(written)
    })
}

fn has_prefix(name: &str, prefix: &str) -> bool {
    name.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// The `condition` of a key or preset is an expression too, unless XM001 reports it as a list.
fn is_key_condition(context: &RuleContext, section: &SectionModel, line: &LineModel) -> bool {
    key_lists::is_key(section)
        && line.command.as_deref() == Some("condition")
        && !key_lists::rejected_lists(context, section)
            .iter()
            .any(|list| list.line.scanned.line == line.scanned.line)
}

/// A setting such as `hash`, which the section reads before its command list.
fn is_section_key(context: &RuleContext, section: &SectionModel, line: &LineModel) -> bool {
    let (Some(spec), Some(name)) = (section.spec, line.command.as_deref()) else {
        return false;
    };
    context.lookup.key(spec, name).is_some()
}

/// The key without a `pre` or `post` before it, as the line spells it.
fn written_name<'a>(line: &LineModel, text: &'a str) -> &'a str {
    let key = line.scanned.key.map_or("", |key| key.slice(text));
    let length = line.command.as_ref().map_or(key.len(), String::len);
    let start = key.len().saturating_sub(length);
    key.get(start..).unwrap_or(key)
}
