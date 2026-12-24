//! Arguments that stand in a fixed order between commas:
//! of a draw command, `store`, a function or a `->member(…)`.

use super::kinds::{Probe, describe};
use super::members;
use super::split::{at_commas, at_outer_commas, is_balanced, is_blank, words};
use crate::lookup::Lookup;
use crate::rules::empty_group;
use crate::rules::empty_value::is_known_variable;
use crate::rules::{Finding, RuleContext};
use crate::scan::Span;
use crate::spec::{ArgumentKind, ArgumentSyntax};

/// What belongs in one position.
#[derive(Clone, Copy)]
pub struct Place {
    /// `None` if what fits there can't be decided from the text.
    pub kind: Option<ArgumentKind>,
    pub noun: &'static str,
}

impl From<ArgumentKind> for Place {
    fn from(kind: ArgumentKind) -> Self {
        Self {
            kind: Some(kind),
            noun: describe(kind),
        }
    }
}

/// What a blank expression does to a DLL that doesn't check for one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BlankEffect {
    Rejected,
    /// The game crashes, on the versions named here.
    Crash(&'static str),
}

pub struct ArgumentList<'a> {
    pub name: &'a str,
    pub syntax: ArgumentSyntax,
    pub places: Vec<Place>,
    /// The span the arguments are in.
    pub value: Span,
    pub blank_effect: BlankEffect,
    /// Whether the kinds need a check: the grammar has done it on a line without an issue.
    pub checks_kinds: bool,
}

/// What the checks of a list share.
pub struct Reader<'a, 'p> {
    pub context: &'a RuleContext<'a>,
    /// The index of the section in the file.
    pub section: usize,
    pub text: &'a str,
    pub lookup: &'static Lookup,
    pub probe: &'a mut Probe<'p>,
}

impl ArgumentList<'_> {
    pub fn findings(&self, reader: &mut Reader) -> Vec<Finding> {
        let arguments = self.split(reader.text);
        if self.places.is_empty() && arguments.iter().all(|a| is_blank(*a)) {
            return Vec::new();
        }

        if let Some(found) = self.bracket_comma(&arguments, reader.text) {
            return vec![found];
        }
        if let Some(found) = self.trailing_comma(&arguments) {
            return vec![found];
        }

        let blank = self.blank(&arguments, reader);
        if blank.is_none() && arguments.len() != self.places.len() {
            return vec![self.wrong_count(&arguments, reader)];
        }

        let mut findings: Vec<Finding> = blank.into_iter().collect();
        if self.checks_kinds {
            findings.extend(self.wrong_kinds(&arguments, reader));
        }
        findings
    }

    fn split(&self, text: &str) -> Vec<Span> {
        match self.syntax {
            ArgumentSyntax::Commas => at_commas(self.value, text),
            _ => at_outer_commas(self.value, text),
        }
    }

    /// A comma in a call or an index, where the DLL separates arguments too.
    fn bracket_comma(&self, arguments: &[Span], text: &str) -> Option<Finding> {
        let intended = at_outer_commas(self.value, text);
        if intended.len() == arguments.len() || !is_balanced(self.value.slice(text)) {
            return None;
        }

        let cut = arguments
            .iter()
            .find(|argument| !is_balanced(argument.slice(text)))?;
        Some(self.report(format!(
            "`{}` separates its arguments at every comma, also inside brackets: `{}` is read as one",
            self.name,
            cut.slice(text)
        )))
    }

    fn trailing_comma(&self, arguments: &[Span]) -> Option<Finding> {
        let (written, rest) = arguments.split_at_checked(self.places.len())?;
        let is_trailing = !rest.is_empty()
            && rest.iter().all(|a| is_blank(*a))
            && !written.iter().any(|a| is_blank(*a));

        is_trailing.then(|| {
            self.report(format!(
                "{}: remove the trailing comma{}",
                self.count_text(arguments.len()),
                plural(rest.len())
            ))
        })
    }

    fn blank(&self, arguments: &[Span], reader: &mut Reader) -> Option<Finding> {
        let positions: Vec<String> = (1..)
            .zip(arguments)
            .filter(|(_, argument)| is_blank(**argument))
            .map(|(position, _): (usize, _)| position.to_string())
            .collect();
        if positions.is_empty() {
            return None;
        }
        // `region()` skips nothing in particular.
        if arguments.len() == 1 && self.places.len() > 1 {
            return Some(self.report(format!("{}{}", self.count_text(0), self.signature())));
        }

        let effect = match self.blank_effect {
            BlankEffect::Crash(versions) if self.reaches_blank(arguments, reader) => {
                format!("a skipped value crashes the game on {versions}")
            }
            _ => "the DLL rejects the line".to_string(),
        };
        Some(self.report(format!(
            "`{}` skips argument{} {}: {effect}",
            self.name,
            plural(positions.len()),
            positions.join(", ")
        )))
    }

    /// Whether the DLL gets to the first blank argument and reads it as an expression:
    /// it stops at the first argument it can't read.
    fn reaches_blank(&self, arguments: &[Span], reader: &mut Reader) -> bool {
        for (place, argument) in self.places.iter().zip(arguments) {
            if is_blank(*argument) {
                return place.kind == Some(ArgumentKind::Expression);
            }
            if !reader.fits(*place, *argument) || reader.has_unknown_variable(*argument) {
                return false;
            }
        }
        false
    }

    fn wrong_count(&self, arguments: &[Span], reader: &Reader) -> Finding {
        let hint = if self.lacks_commas(arguments, reader.text) {
            ": separate them with commas".to_string()
        } else {
            self.signature()
        };
        self.report(format!("{}{hint}", self.count_text(arguments.len())))
    }

    /// Whether spaces stand where commas belong. Spaces inside an expression are fine,
    /// so this only looks at a line that the grammar can't read.
    fn lacks_commas(&self, arguments: &[Span], text: &str) -> bool {
        let parts = arguments.iter().map(|a| words(*a, text).len());
        self.checks_kinds && parts.sum::<usize>() == self.places.len()
    }

    fn wrong_kinds(&self, arguments: &[Span], reader: &mut Reader) -> Vec<Finding> {
        let mut wrong = Vec::new();
        for (index, (place, argument)) in self.places.iter().zip(arguments).enumerate() {
            if !is_blank(*argument) && !reader.fits(*place, *argument) {
                wrong.push(index);
            }
        }
        if wrong.is_empty() {
            return self.ignored_members(arguments, reader.text);
        }

        let is_complete =
            arguments.len() == self.places.len() && !arguments.iter().any(|a| is_blank(*a));
        if is_complete && let Some((first, second)) = self.swapped(arguments, reader) {
            return vec![self.report(format!(
                "arguments {} and {} of `{}` are swapped: it takes {}",
                first + 1,
                second + 1,
                self.name,
                self.order()
            ))];
        }

        wrong
            .into_iter()
            .map(|index| self.wrong_kind(index, arguments[index], reader))
            .collect()
    }

    fn ignored_members(&self, arguments: &[Span], text: &str) -> Vec<Finding> {
        let placed = self.places.iter().zip(arguments);
        placed
            .filter(|(place, _)| place.kind == Some(ArgumentKind::Target))
            .filter_map(|(_, argument)| members::ignored(self.name, *argument, text))
            .collect()
    }

    fn wrong_kind(&self, index: usize, argument: Span, reader: &mut Reader) -> Finding {
        let written = argument.slice(reader.text);
        let place = self.places[index];

        let fits = |code: &str| {
            reader
                .probe
                .fits(ArgumentKind::Expression, code, reader.lookup)
        };
        if place.kind == Some(ArgumentKind::Expression) && empty_group::is_the_issue(written, fits)
        {
            let message = format!(
                "argument {} of `{}` has {}",
                index + 1,
                self.name,
                empty_group::PROBLEM
            );
            return Finding::new(argument, message);
        }

        Finding::new(
            argument,
            format!(
                "argument {} of `{}` must be {}, got `{written}`",
                index + 1,
                self.name,
                place.noun
            ),
        )
    }

    /// Two arguments that would fit if they changed places.
    fn swapped(&self, arguments: &[Span], reader: &mut Reader) -> Option<(usize, usize)> {
        let count = arguments.len();
        let pairs =
            (0..count).flat_map(|first| (first + 1..count).map(move |second| (first, second)));

        for (first, second) in pairs {
            // Two arguments of one kind are wrong in either order.
            if self.places[first].noun == self.places[second].noun {
                continue;
            }

            let mut reordered = arguments.to_vec();
            reordered.swap(first, second);

            let mut placed = self.places.iter().zip(reordered);
            if placed.all(|(place, argument)| reader.fits(*place, argument)) {
                return Some((first, second));
            }
        }
        None
    }

    fn count_text(&self, count: usize) -> String {
        let expected = match self.places.len() {
            0 => "no arguments".to_string(),
            n => format!("{n} argument{}", plural(n)),
        };
        format!("`{}` takes {expected}, got {count}", self.name)
    }

    /// The expected arguments, unless they are all the same.
    fn signature(&self) -> String {
        let is_uniform = self
            .places
            .windows(2)
            .all(|pair| pair[0].noun == pair[1].noun);
        if is_uniform {
            return String::new();
        }
        format!(": {}", self.order())
    }

    fn order(&self) -> String {
        let nouns: Vec<&str> = self.places.iter().map(|place| place.noun).collect();
        match nouns.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{}, then {last}", rest.join(", ")),
            _ => nouns.concat(),
        }
    }

    fn report(&self, message: String) -> Finding {
        Finding::new(self.value, message)
    }
}

impl Reader<'_, '_> {
    fn fits(&mut self, place: Place, argument: Span) -> bool {
        let written = argument.slice(self.text);
        place
            .kind
            .is_none_or(|kind| self.probe.fits(kind, written, self.lookup))
    }

    /// Whether the argument has a variable that XM203 reports, or a name this can't look up.
    fn has_unknown_variable(&self, argument: Span) -> bool {
        let is_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '\\' | '.' | '-');
        let written = argument.slice(self.text);

        written.split('$').skip(1).any(|rest| {
            let end = rest.find(|c| !is_name(c)).unwrap_or(rest.len());
            let name = format!("${}", &rest[..end]);
            !is_known_variable(self.context, self.section, &name, argument)
        })
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}
