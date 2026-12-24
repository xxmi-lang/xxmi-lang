//! Spec-driven lint core for XXMI / 3DMigoto mod `.ini` files.

pub mod cancel;
pub mod defaults;
pub mod diagnostic;
pub mod document;
pub mod encoding;
pub mod glob;
pub mod line_issues;
pub mod lint;
pub mod lookup;
pub mod model;
pub mod navigation;
pub mod parse;
pub mod paths;
pub mod profile;
pub mod query;
pub mod rules;
pub mod scan;
pub mod spec;
pub mod suggest;
pub mod trace;
pub mod tree_walk;
pub mod workspace;
