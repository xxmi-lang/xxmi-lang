//! XM201 and XM202: a section reference that resolves to nothing.

use std::collections::HashMap;

use super::inline_comment::comment_start;
use super::{Finding, RuleContext, arguments, key_lists, replace_fix};
use crate::defaults::is_library_global;
use crate::model::{IniFile, Reference, SymbolKind};
use crate::suggest::{did_you_mean, nearest};
use crate::workspace::symbols::{SymbolTable, explicit_namespace};

const PRESET_PREFIX: &str = "preset";

pub fn check_commands(context: &RuleContext) -> Vec<Finding> {
    check_kinds(
        context,
        &[
            SymbolKind::CommandList,
            SymbolKind::CustomShader,
            SymbolKind::Preset,
        ],
    )
}

pub fn check_resources(context: &RuleContext) -> Vec<Finding> {
    check_kinds(context, &[SymbolKind::Resource, SymbolKind::Pool])
}

fn check_kinds(context: &RuleContext, kinds: &[SymbolKind]) -> Vec<Finding> {
    let file = context.file;
    let symbols = context.symbols();
    let whole_names = key_lists::whole_names(context);

    // A missing name is often used on many lines, and the search looks at every section.
    let mut suggestions = HashMap::new();
    let mut findings = Vec::new();
    for reference in file.references.iter().filter(|r| kinds.contains(&r.kind)) {
        if is_resolved(symbols, reference, file)
            || key_lists::is_name_part(&whole_names, reference)
            || is_reported_prefix(context, reference)
        {
            continue;
        }
        // XM206 reports a namespace nobody declares.
        let namespace = explicit_namespace(&reference.text, context.lookup);
        match namespace {
            Some(ns) if !symbols.has_namespace(&ns) => continue,
            Some(_) => {}
            None if is_fallback_global(context, reference) => continue,
            None => {}
        }

        let suggestion = suggestions
            .entry((reference.kind, &reference.text))
            .or_insert_with(|| suggested_name(symbols, reference, file))
            .as_deref();
        findings.push(Finding {
            span: reference.span,
            message: format!(
                "Unresolved {} `{}`.{}",
                describe(reference),
                reference.text,
                did_you_mean(&reference.text, suggestion)
            ),
            fix: replace_fix(reference.span, &reference.text, suggestion.as_slice(), ""),
            severity: None,
        });
    }
    findings
}

fn is_resolved(symbols: &SymbolTable, reference: &Reference, file: &IniFile) -> bool {
    let is_section = |name: &str| {
        symbols
            .resolve_section(reference.kind, name, &file.namespace)
            .is_some()
    };
    if reference.kind != SymbolKind::Preset {
        return is_section(&reference.text);
    }

    // XM115 reports the comment, which the DLL reads as a part of the name.
    let end = comment_start(&reference.text).unwrap_or(reference.text.len());
    let name = reference.text[..end].trim_end();
    // `ParsePreset` takes the name with or without its prefix.
    is_section(name) || is_section(&format!("Preset{name}"))
}

/// Whether XM108 reports the reference as a prefix without a name (`run = CommandList`).
fn is_reported_prefix(context: &RuleContext, reference: &Reference) -> bool {
    let prefix = context.lookup.section_prefix(&reference.text);
    let is_prefix = prefix.is_some_and(|prefix| prefix.len() == reference.text.len());

    let line = context.file.range_of(reference.span).start.line;
    is_prefix && arguments::explains(context, line)
}

/// The closest of the `local_names`, for a preset without the prefix if the reference has none.
fn suggested_name(symbols: &SymbolTable, reference: &Reference, file: &IniFile) -> Option<String> {
    let mut names = local_names(symbols, reference.kind, file);
    let has_prefix = |name: &str| name.to_lowercase().starts_with(PRESET_PREFIX);

    if reference.kind == SymbolKind::Preset && !has_prefix(&reference.text) {
        for name in names.iter_mut().filter(|name| has_prefix(name)) {
            name.drain(..PRESET_PREFIX.len());
        }
    }
    nearest(&reference.text, names.iter().map(String::as_str)).map(str::to_string)
}

/// Older mods call library sections that the library defines without a namespace
/// (`CommandListSkinTexture`). With no MI to say which library applies, that is no error;
/// this is XM201's alone, XM202 keeps reporting unresolved resources.
fn is_fallback_global(context: &RuleContext, reference: &Reference) -> bool {
    matches!(
        reference.kind,
        SymbolKind::CommandList | SymbolKind::CustomShader
    ) && context.workspace.profile_is_fallback(context.file)
        && is_library_global(reference.kind, &reference.text)
}

/// Names of symbols of `kind` reachable from `file` without a namespace, for suggestions.
fn local_names(symbols: &SymbolTable, kind: SymbolKind, file: &IniFile) -> Vec<String> {
    let own = format!("\\{}\\", file.namespace.to_lowercase());
    symbols
        .all_sections()
        .filter(|s| s.kind == kind)
        .map(|s| {
            let in_own =
                !file.namespace.is_empty() && s.qualified_name.to_lowercase().contains(&own);
            if in_own {
                strip_namespace(&s.qualified_name)
            } else {
                s.qualified_name.clone()
            }
        })
        .collect()
}

/// `name.replace(/\\.*\\/, '')`: the first backslash through the last one.
fn strip_namespace(name: &str) -> String {
    match (name.find('\\'), name.rfind('\\')) {
        (Some(first), Some(last)) if first < last => {
            format!("{}{}", &name[..first], &name[last + 1..])
        }
        _ => name.to_string(),
    }
}

fn describe(reference: &Reference) -> &'static str {
    match reference.kind {
        SymbolKind::CommandList => "command list",
        SymbolKind::CustomShader => "custom shader",
        SymbolKind::Pool => "resource pool",
        other => other.as_str(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespace_segment_is_removed_greedily() {
        assert_eq!(strip_namespace("CommandList\\ZZMI\\Foo"), "CommandListFoo");
        assert_eq!(strip_namespace("CommandList\\A\\B\\Foo"), "CommandListFoo");
        assert_eq!(strip_namespace("CommandListFoo"), "CommandListFoo");
    }
}
