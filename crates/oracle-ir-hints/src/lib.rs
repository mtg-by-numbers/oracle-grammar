//! Derived hints over Oracle IR, for a backend that executes the rules.
//!
//! The typed tree states what a face's text says. A hint restates something
//! the tree already determines in the form an execution backend asks for it.
//! Every function here reads a validated tree and returns a value; none edits
//! the tree, reads card text, calls the grammar or chooses between readings.
//! A hint that cannot be derived is an error, never a guess.
//!
//! See `docs/engine-hints/STRUCTURE.md` for where each proposed hint would
//! live and why only these two are prototyped.
mod class;
mod extents;
mod walk;

pub use class::{AbilityClass, CLASS_VERSION, ClassId, ability_class, face_classes};
pub use extents::{Bound, Extents, face_extents};

/// Why a hint was not derived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HintError {
    /// The schema table for the compiled IR could not be read.
    Schema(String),
    /// A node does not have the shape its declared type gives it.
    Shape { ty: String, problem: &'static str },
    /// The tree is deeper or larger than the stated walk limit.
    Limit(&'static str),
}

impl std::fmt::Display for HintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Schema(problem) => write!(f, "schema: {problem}"),
            Self::Shape { ty, problem } => write!(f, "{ty}: {problem}"),
            Self::Limit(limit) => write!(f, "hint walk limit: {limit}"),
        }
    }
}

impl std::error::Error for HintError {}

#[cfg(test)]
mod tests;
