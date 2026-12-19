//! Conservative token requirements from the loaded productions. Collisions
//! can keep an impossible alternative in the search, but cannot prune a match.
use super::{Alternative, Rule, RuleId, Sym};
use crate::tokens::{Token, literal_number};
use std::hash::{Hash, Hasher};

type Mask = u128;
const TRANSITIVE_PASSES: usize = 6;
const MAX_SYMBOLS: usize = 524_288;

#[derive(Debug, Default)]
pub(crate) struct ReadRequirements(Vec<Box<[Mask]>>);

fn mask(value: impl Hash) -> Mask {
    let mut hash = rustc_hash::FxHasher::default();
    value.hash(&mut hash);
    let bits = hash.finish();
    (1 << (bits & 63)) | (1 << (64 + ((bits >> 32) & 63)))
}

fn terminal(sym: &Sym) -> Mask {
    match sym {
        // Numerals accept either their literal word or a numeric token.
        Sym::Word(word) if literal_number(word).is_none() => mask((0u8, word)),
        Sym::Mark(mark) => mask((1u8, mark)),
        _ => 0,
    }
}

/// An alternative's own terminals, hashed once, and the rules it refers to.
struct Parts {
    terminals: Mask,
    rules: Vec<RuleId>,
}

impl Parts {
    fn of(alt: &Alternative) -> Self {
        let mut parts = Self {
            terminals: 0,
            rules: Vec::new(),
        };
        for sym in &alt.syms {
            match sym {
                Sym::Rule(rule) => parts.rules.push(*rule),
                other => parts.terminals |= terminal(other),
            }
        }
        parts
    }

    fn mask(&self, required: &[Mask]) -> Mask {
        self.rules
            .iter()
            .fold(self.terminals, |mask, rule| mask | required[*rule as usize])
    }
}

impl ReadRequirements {
    pub(super) fn build(rules: &[Rule]) -> Self {
        let mut symbols = 0usize;
        for alt in rules.iter().flat_map(|rule| &rule.alternatives) {
            symbols = symbols.saturating_add(1 + alt.syms.len());
            if symbols > MAX_SYMBOLS {
                return Self::default();
            }
        }
        let parts: Vec<Vec<Parts>> = rules
            .iter()
            .map(|rule| rule.alternatives.iter().map(Parts::of).collect())
            .collect();
        let mut required = vec![0; rules.len()];
        for _ in 0..TRANSITIVE_PASSES {
            let mut changed = false;
            for (index, alternatives) in parts.iter().enumerate() {
                let next = alternatives
                    .iter()
                    .map(|alt| alt.mask(&required))
                    .reduce(|left, right| left & right)
                    .unwrap_or(0);
                changed |= next != required[index];
                required[index] = next;
            }
            if !changed {
                break;
            }
        }
        Self(
            parts
                .iter()
                .map(|alternatives| alternatives.iter().map(|alt| alt.mask(&required)).collect())
                .collect(),
        )
    }

    pub(crate) fn rule(&self, rule: RuleId) -> &[Mask] {
        self.0.get(rule as usize).map_or(&[], Box::as_ref)
    }
}

pub(crate) fn suffix_masks(tokens: &[Token]) -> Vec<Mask> {
    let mut suffix = vec![0; tokens.len() + 1];
    for (index, token) in tokens.iter().enumerate().rev() {
        let bits = match token {
            Token::Word(word) => mask((0u8, word)),
            Token::Mark(mark) => mask((1u8, mark)),
            _ => 0,
        };
        suffix[index] = suffix[index + 1] | bits;
    }
    suffix
}
