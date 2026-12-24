//! A `->member` or `@` on a target where the DLL wants the resource itself:
//! `ResourceCopyTarget::ParseTarget` reads it, and the command makes no use of it.

use crate::diagnostic::Severity;
use crate::rules::Finding;
use crate::scan::Span;

/// What the DLL reads for a pool or a slot, but not for `Resource…` (its mode is outside `RESOURCE_MASK`).
const NOT_OF_A_RESOURCE: [&str; 4] = ["index", "lastframe", "elementformat", "elementoffset"];

/// The target and the part of it that is ignored.
pub fn split(target: &str) -> Option<(&str, &str)> {
    if let Some(resource) = target.strip_prefix('@') {
        return Some((resource, "@"));
    }

    let (resource, member) = target.split_at(outer_arrow(target)?);
    is_read(resource, member).then_some((resource, member))
}

/// The first `->` outside brackets, unless a bracket before it closes nothing.
pub fn outer_arrow(target: &str) -> Option<usize> {
    let mut depth = 0i32;

    for (at, c) in target.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth == 0 => return None,
            ')' | ']' => depth -= 1,
            '-' if depth == 0 && target[at..].starts_with("->") => return Some(at),
            _ => {}
        }
    }
    None
}

fn is_read(resource: &str, member: &str) -> bool {
    let name = member.trim_start_matches("->").split('(').next();
    let is_resource = resource.to_lowercase().starts_with("resource");
    let is_unread = |unread: &&str| name.is_some_and(|name| name.eq_ignore_ascii_case(unread));
    !(is_resource && NOT_OF_A_RESOURCE.iter().any(is_unread))
}

/// A warning for the ignored part of an argument that is a target.
pub fn ignored(command: &str, target: Span, text: &str) -> Option<Finding> {
    let (resource, part) = split(target.slice(text))?;
    Some(Finding {
        severity: Some(Severity::Warning),
        ..Finding::new(
            target,
            format!("`{command}` uses `{resource}` itself: the DLL ignores `{part}`"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_stands_outside_brackets() {
        assert_eq!(split("vb0->offset"), Some(("vb0", "->offset")));
        assert_eq!(
            split("PoolA[ResourceA->size]->region(vb0->size, 1)"),
            Some(("PoolA[ResourceA->size]", "->region(vb0->size, 1)"))
        );
        assert_eq!(split("PoolA[ResourceA->size]"), None);
        assert_eq!(split("PoolA]->size"), None);
        assert_eq!(split("@ResourceA"), Some(("ResourceA", "@")));
    }

    #[test]
    fn a_resource_has_no_member_of_a_pool() {
        assert_eq!(split("ResourceA->Index"), None);
        assert_eq!(split("PoolA[0]->index"), Some(("PoolA[0]", "->index")));
    }
}
