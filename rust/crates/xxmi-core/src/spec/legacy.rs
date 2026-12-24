//! What spec files from before 1.1.0 say about arguments: a count, without kinds or separators.

use serde::Deserialize;

use super::{ArgumentKind, ArgumentSyntax, CommandKind, SpecArguments};

/// The one counted command that takes more than expressions.
const STORE_KINDS: [ArgumentKind; 3] = [
    ArgumentKind::Variable,
    ArgumentKind::Target,
    ArgumentKind::Expression,
];

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyArguments {
    arg_count: Option<usize>,
    /// The count leaves out the resource that comes first.
    #[serde(default)]
    indirect: bool,
}

impl LegacyArguments {
    /// The same arguments as a current file lists them.
    pub fn to_arguments(&self, name: &str, kind: CommandKind) -> Option<SpecArguments> {
        let count = self.arg_count?;

        Some(SpecArguments {
            syntax: separator(kind),
            kinds: self.kinds(name, count),
            required: None,
            options: Vec::new(),
            sections: Vec::new(),
            only_with_ref: Vec::new(),
            ignores_others: false,
        })
    }

    fn kinds(&self, name: &str, count: usize) -> Vec<ArgumentKind> {
        if name == "store" && count == STORE_KINDS.len() {
            return STORE_KINDS.to_vec();
        }

        let resource = self.indirect.then_some(ArgumentKind::Target);
        let expressions = std::iter::repeat_n(ArgumentKind::Expression, count);
        resource.into_iter().chain(expressions).collect()
    }
}

/// Only the draw commands split at every comma, also inside brackets.
fn separator(kind: CommandKind) -> ArgumentSyntax {
    match kind {
        CommandKind::Draw => ArgumentSyntax::Commas,
        _ => ArgumentSyntax::OuterCommas,
    }
}
