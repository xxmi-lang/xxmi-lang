//! Commands that take their whole value as one argument:
//! `run`, `handling`, `special`, `checktextureoverride` and `reset_per_frame_limits`.

use super::Line;
use super::members;
use super::options::Options;
use crate::diagnostic::Severity;
use crate::rules::Finding;
use crate::scan::Span;
use crate::spec::{ArgumentKind, SpecArguments};

/// The DLL's own sections stand in for a section of the same kind.
const BUILTIN_PREFIX: &str = "builtin";

pub fn findings(line: &mut Line, arguments: &SpecArguments, options: &Options) -> Vec<Finding> {
    let written = line.value.slice(line.text());
    if options.has(written) {
        return Vec::new();
    }

    let found = match arguments.kinds[..] {
        [ArgumentKind::Option] => Some(not_an_option(line, options)),
        [ArgumentKind::Section] => line
            .wrong_section(arguments, line.value)
            .or_else(|| several_sections(line)),
        // The grammar has checked a line that it can read.
        [kind] if line.has_issue => {
            if line.fits(kind, written) {
                members::ignored(&line.name, line.value, line.text())
            } else {
                let wanted = line.wanted(arguments);
                Some(line.report(format!("`{}` takes {wanted}, got `{written}`", line.name)))
            }
        }
        _ => None,
    };
    found.into_iter().collect()
}

fn not_an_option(line: &Line, options: &Options) -> Finding {
    let written = line.value.slice(line.text());
    Finding {
        fix: options.fix(line.value, written),
        ..line.report(format!(
            "`{}` takes {}, got `{written}`.{}",
            line.name,
            options.list("or"),
            options.suggestion(written)
        ))
    }
}

/// Several names where the DLL looks up the whole value as one.
fn several_sections(line: &Line) -> Option<Finding> {
    let file = line.context.file;
    let mut named = file
        .references
        .iter()
        .filter(|r| line.value.start <= r.span.start && r.span.end <= line.value.end);
    let (first, _second) = (named.next()?, named.next()?);

    let written = line.value.slice(line.text());
    let is_one_name = line
        .context
        .symbols()
        .resolve_section(first.kind, written, &file.namespace)
        .is_some();
    (!is_one_name).then(|| {
        line.report(format!(
            "`{}` takes one section name, got `{written}`",
            line.name
        ))
    })
}

impl Line<'_> {
    /// A name that no section of the wanted kinds can have.
    pub(super) fn wrong_section(&self, arguments: &SpecArguments, name: Span) -> Option<Finding> {
        let written = name.slice(self.text()).to_lowercase();
        let base = written.strip_prefix(BUILTIN_PREFIX).unwrap_or(&written);
        let is_possible = arguments.sections.is_empty()
            || arguments
                .sections
                .iter()
                .any(|s| base.starts_with(&s.to_lowercase()));
        if is_possible {
            return None;
        }

        let message = format!(
            "`{}` takes {}, got `{}`",
            self.name,
            self.wanted(arguments),
            name.slice(self.text())
        );
        if !arguments.ignores_others {
            return Some(Finding::new(name, message));
        }
        Some(Finding {
            severity: Some(Severity::Warning),
            ..Finding::new(name, format!("{message}: the DLL ignores it"))
        })
    }
}
