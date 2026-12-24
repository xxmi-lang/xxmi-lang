//! An index that a pool with `pool_index_type = static` doesn't take:
//! `ParseTargetPool` reads it with `wcstof` when it loads the file.

use super::{has_prefix, kinds, targets};
use crate::model::{Reference, SymbolKind};
use crate::rules::byte_stride::single_value;
use crate::rules::{Finding, RuleContext};

/// Every index of a static pool that isn't a plain number.
/// What stands inside such an index has to go with it, so it isn't reported on its own.
pub fn wrong_indexes(context: &RuleContext) -> Vec<Finding> {
    let references = context.file.references.iter();
    let pools = references.filter(|reference| reference.kind == SymbolKind::Pool);
    let mut findings: Vec<Finding> = Vec::new();

    for pool in pools {
        let last = findings.last();
        if last.is_none_or(|found| pool.span.start >= found.span.end) {
            findings.extend(wrong_index(context, pool));
        }
    }
    findings
}

fn wrong_index(context: &RuleContext, reference: &Reference) -> Option<Finding> {
    let written = reference.span.slice(context.text);
    let index = targets::index_of(written)?;
    // The lookup goes first: the other two read the whole index, and indexes can be nested.
    if !is_static(context, reference) || targets::is_whole_pool(written) || is_number(index) {
        return None;
    }

    let pool = &reference.text;
    let message = format!(
        "`{pool}` has `pool_index_type = static`: its index has to be a plain number, got `{index}`"
    );
    Some(Finding::new(reference.span, message))
}

/// `wcstof` skips the blanks before a number and reads hex floats too,
/// so whatever starts with `0x` passes.
fn is_number(index: &str) -> bool {
    let index = index.trim_start();
    let unsigned = index.strip_prefix(['+', '-']).unwrap_or(index);
    has_prefix(unsigned, "0x") || kinds::is_number(index)
}

fn is_static(context: &RuleContext, pool: &Reference) -> bool {
    let Some((_, owner, section)) = context.only_section(SymbolKind::Pool, &pool.text) else {
        return false;
    };
    let index_type = single_value(&owner.text, &section.lines, "pool_index_type");
    index_type.is_some_and(|value| value.slice(&owner.text).eq_ignore_ascii_case("static"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_like_wcstof() {
        let read = ["0", "-1", "+2.5", " 3", "0x1F", "-0x10", "0x1.8p3", "1e2"];
        assert!(read.into_iter().all(is_number));

        let rejected = ["$i", "1 + 1", "0b11", "1 ", "x", ""];
        assert!(!rejected.into_iter().any(is_number));
    }
}
