//! XM105: a value outside the enum table the DLL parses the key against.

use super::{Finding, RuleContext, key_lists, replace_fix};
use crate::lookup::eq_caseless;
use crate::model::{LineModel, SectionModel};
use crate::scan::Span;
use crate::spec::{SectionKind, SpecEnum};
use crate::suggest::did_you_mean;

const FORMATS: &str = "DXGIFormats";

pub fn check(context: &RuleContext) -> Vec<Finding> {
    let sections = context.file.sections.iter();
    sections
        .flat_map(|section| {
            let lines = section.lines.iter();
            lines.filter_map(|line| line_finding(context, section, line))
        })
        .collect()
}

fn line_finding(
    context: &RuleContext,
    section: &SectionModel,
    line: &LineModel,
) -> Option<Finding> {
    let (key, value) = (line.scanned.key?, line.scanned.value?);
    if value.start == value.end {
        return None;
    }

    let table = enum_table(context, section, line)?;
    let names: Vec<&str> = table.values.iter().map(|v| v.name.as_str()).collect();
    let value = if key_lists::is_enum_list(section, line, context.text) {
        first_unknown_item(value, context.text, &names)?
    } else {
        value
    };

    let written = value.slice(context.text);
    let name = value_name(written, table)?;
    if names.iter().any(|known| eq_caseless(known, name)) {
        return None;
    }

    let prefix = &written[..written.len() - name.len()];
    let message = format!(
        "Invalid {} \"{written}\".{}",
        key.slice(context.text),
        did_you_mean(name, names.iter().copied())
    );
    Some(Finding {
        fix: replace_fix(value, name, &names, prefix),
        ..Finding::new(value, message)
    })
}

/// The table that the key of `line` takes its value from, unless it is empty.
fn enum_table(
    context: &RuleContext,
    section: &SectionModel,
    line: &LineModel,
) -> Option<&'static SpecEnum> {
    let spec = section.spec?;
    let key = if spec.kind == SectionKind::CommandList {
        line.command.as_deref()?
    } else {
        line.scanned.key?.slice(context.text)
    };

    let key = context.lookup.key(spec, key)?;
    let table = context
        .lookup
        .enum_table(enum_table_name(&key.value_type)?)?;
    (!table.values.is_empty()).then_some(table)
}

/// What the DLL looks up in `table`, unless it takes the value as a number.
fn value_name<'a>(written: &'a str, table: &SpecEnum) -> Option<&'a str> {
    if table.name != FORMATS {
        return Some(written);
    }

    // ParseFormatString: numeric value, or a name with an optional DXGI_FORMAT_ prefix.
    let is_number = written.bytes().all(|b| b.is_ascii_digit());
    (!is_number).then(|| strip_format_prefix(written))
}

/// A blank item is fine: that step of the cycle keeps the default.
fn first_unknown_item(list: Span, text: &str, values: &[&str]) -> Option<Span> {
    key_lists::items(list, text).find(|item| {
        let written = item.slice(text);
        !written.is_empty() && !values.iter().any(|v| eq_caseless(v, written))
    })
}

/// `^enum:(\w+)$`
fn enum_table_name(value_type: &str) -> Option<&str> {
    let name = value_type.strip_prefix("enum:")?;
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    (!name.is_empty() && name.chars().all(is_word)).then_some(name)
}

pub(super) fn strip_format_prefix(value: &str) -> &str {
    const PREFIX: &str = "DXGI_FORMAT_";
    match value.get(..PREFIX.len()) {
        Some(head) if head.eq_ignore_ascii_case(PREFIX) => &value[PREFIX.len()..],
        _ => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_names() {
        assert_eq!(enum_table_name("enum:DXGIFormats"), Some("DXGIFormats"));
        assert_eq!(enum_table_name("enum:"), None);
        assert_eq!(enum_table_name("flags:ResourceCPUAccessFlagNames"), None);
        assert_eq!(enum_table_name("string"), None);
    }

    #[test]
    fn format_prefix_is_optional_and_caseless() {
        assert_eq!(strip_format_prefix("dxgi_format_R8"), "R8");
        assert_eq!(strip_format_prefix("R8"), "R8");
    }
}
