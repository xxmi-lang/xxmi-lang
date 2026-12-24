//! Resources, slots, pools and filters that the grammar takes for a target
//! and the DLL's `ResourceCopyTarget` doesn't.

use super::options::Options;
use super::split::words;
use super::{Line, has_prefix};
use crate::rules::Finding;
use crate::scan::Span;

/// `ParseTargetPipelineSlot`: the slots of each kind.
const SLOTS: [(&str, u32); 3] = [("o", 8), ("vb", 32), ("so", 4)];

/// The slots that every shader stage has, after `vs-` and the like.
const STAGE_SLOTS: [(&str, u32); 3] = [("t", 128), ("u", 64), ("cb", 14)];

/// Targets with `source_only` in `ParseTargetPipelineSlot`.
const SOURCE_ONLY: [&str; 7] = [
    "bb",
    "null",
    "r_bb",
    "f_bb",
    "iniparams",
    "cursor_mask",
    "cursor_color",
];

/// Whether `code` can't be a target, whatever the file declares.
pub fn is_impossible(code: &str) -> bool {
    has_prefix(code, "filter") || missing_slot(code).is_some()
}

/// Why nothing can be set to `name`.
pub fn not_assignable(name: &str) -> Option<String> {
    if SOURCE_ONLY
        .iter()
        .any(|only| only.eq_ignore_ascii_case(name))
    {
        return Some(format!("`{name}` can only be read, not set"));
    }

    let (kind, count) = missing_slot(name)?;
    let last = count - 1;
    Some(format!(
        "`{name}` doesn't exist: the last slot is `{kind}{last}`"
    ))
}

/// The kind and count of the slots, if `code` has a number past the last one.
fn missing_slot(code: &str) -> Option<(&str, u32)> {
    let slot = code.split("->").next().unwrap_or(code);
    let kind = slot.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = &slot[kind.len()..];
    if number.is_empty() {
        return None;
    }

    let (name, slots) = match kind.split_once('-') {
        Some((stage, name)) if stage.len() == 2 => (name, STAGE_SLOTS),
        Some(_) => return None,
        None => (kind, SLOTS),
    };
    let (_, count) = slots
        .into_iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))?;

    // A number too long for `u32` is past the last slot too.
    let exists = number.parse().is_ok_and(|number: u32| number < count);
    (!exists).then_some((kind, count))
}

/// A whole pool where `ParseCommandListResourceCopyTargetDirective` wants a resource,
/// or one that is copied: the DLL only links a pool to another.
pub fn wrong_pool(line: &Line, options: &Options) -> Option<Finding> {
    let text = line.text();
    let name = &line.name;
    let written = words(line.value, text);
    let mut sources = written.iter().filter(|word| !options.has(word.slice(text)));
    let (Some(source), None) = (sources.next(), sources.next()) else {
        return None;
    };

    let pool = source.slice(text);
    if !is_whole_pool(pool) {
        return None;
    }
    if index_of(pool) == Some("*") {
        let message = format!("`{pool}` can only be set, not read");
        return Some(Finding::new(*source, message));
    }
    if is_slot_group(name) {
        return without_bounds(name, *source, text);
    }
    if !is_whole_pool(name) {
        let message =
            format!("`{name}` takes one resource, not a whole pool: `{pool}` needs an index");
        return Some(Finding::new(*source, message));
    }

    let copy = written
        .iter()
        .find(|word| word.slice(text).eq_ignore_ascii_case("copy"))?;
    let problem = "the DLL only takes `ref` or `copy_desc` between pools";
    let message = format!("`{name}` can't be set with `copy`: {problem}");
    Some(Finding::new(*copy, message))
}

/// `parse_slot_range_operation`: a pool set to a range of slots needs a range too.
fn without_bounds(slots: &str, source: Span, text: &str) -> Option<Finding> {
    let pool = source.slice(text);
    if !is_range(slots) || is_range(pool) {
        return None;
    }

    let message =
        format!("`{slots}` takes a range of a pool, not a whole pool: `{pool}` needs an index");
    Some(Finding::new(source, message))
}

/// `PoolA`, `PoolA[*]` or `PoolA[0:3]`, but not `PoolA[0]`.
pub fn is_whole_pool(code: &str) -> bool {
    let is_group = || index_of(code).is_none_or(|index| index == "*" || index.contains(':'));
    has_prefix(code, "pool") && !code.contains("->") && is_group()
}

/// `ps-t[0:3]` or `ps-t[FilterA]`: these have rules of their own.
fn is_slot_group(code: &str) -> bool {
    let is_group = |index: &str| index.contains(':') || has_prefix(index, "filter");
    !has_prefix(code, "pool") && index_of(code).is_some_and(is_group)
}

/// `PoolA[0:3]` or `ps-t[0:3]`.
fn is_range(code: &str) -> bool {
    index_of(code).is_some_and(|index| index.contains(':'))
}

pub fn index_of(code: &str) -> Option<&str> {
    let (_, index) = code.strip_suffix(']')?.split_once('[')?;
    Some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_end_where_the_dll_does() {
        let last = [
            "o7",
            "vb31",
            "so3",
            "ps-t127",
            "cs-u63",
            "vs-cb13",
            "ib",
            "x200",
            "ps-t[200]",
            "PoolA[ps-t200->size]",
        ];
        assert!(!last.into_iter().any(is_impossible));

        let missing = [
            "o8",
            "VB32",
            "so4",
            "ps-t128",
            "cs-u64",
            "vs-cb14",
            "ps-t99999999999",
            "ps-t200->size",
        ];
        assert!(missing.into_iter().all(is_impossible));
    }

    #[test]
    fn a_pool_with_one_index_is_one_resource() {
        assert!(
            ["PoolA", "poola[*]", "PoolA[0:3]"]
                .into_iter()
                .all(is_whole_pool)
        );

        let single = ["PoolA[0]", "PoolA[$a + 1]", "PoolA->size", "ResourceA"];
        assert!(!single.into_iter().any(is_whole_pool));
    }
}
