//! The words a command takes by name.

use crate::lookup::{Lookup, eq_caseless};
use crate::rules::{FixSpec, replace_fix};
use crate::scan::Span;
use crate::spec::{MatchKind, SpecArguments, SpecCommand};
use crate::suggest::did_you_mean;

pub struct Options {
    names: Vec<(&'static str, MatchKind)>,
}

impl Options {
    /// The command's special values, then the options of its arguments.
    pub fn new(
        command: Option<&'static SpecCommand>,
        arguments: &'static SpecArguments,
        lookup: &Lookup,
    ) -> Self {
        let values = command.into_iter().flat_map(|command| &command.values);
        let mut names: Vec<_> = values.map(|v| (v.name.as_str(), v.match_kind)).collect();

        for option in &arguments.options {
            let table = option
                .strip_prefix("enum:")
                .and_then(|name| lookup.enum_table(name));
            match table {
                Some(table) => {
                    names.extend(
                        table
                            .values
                            .iter()
                            .map(|v| (v.name.as_str(), MatchKind::Exact)),
                    );
                }
                None => names.push((option.as_str(), MatchKind::Exact)),
            }
        }
        Self { names }
    }

    pub fn has(&self, word: &str) -> bool {
        self.names
            .iter()
            .any(|(name, match_kind)| match match_kind {
                MatchKind::Exact => eq_caseless(name, word),
                MatchKind::Prefix => word.to_lowercase().starts_with(name),
            })
    }

    pub fn list(&self, conjunction: &str) -> String {
        let quoted: Vec<String> = self
            .names
            .iter()
            .map(|(name, _)| format!("`{name}`"))
            .collect();
        match quoted.split_last() {
            Some((last, rest)) if !rest.is_empty() => {
                format!("{} {conjunction} {last}", rest.join(", "))
            }
            _ => quoted.concat(),
        }
    }

    pub fn suggestion(&self, word: &str) -> String {
        did_you_mean(word, self.words())
    }

    pub fn fix(&self, span: Span, word: &str) -> Option<FixSpec> {
        let candidates: Vec<&str> = self.words().collect();
        replace_fix(span, word, &candidates, "")
    }

    fn words(&self) -> impl Iterator<Item = &'static str> {
        self.names.iter().map(|(name, _)| *name)
    }
}
