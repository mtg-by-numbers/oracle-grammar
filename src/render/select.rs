//! Choosing what a beam keeps. Reading a derivation's words is the dear part of a cut,
//! so each derivation first gets a bound: the likelihood of its words, joined in
//! constant time from parts it shares, and the worth of its choices. A broken rule only
//! takes away, so no score passes its bound. Derivations are then read best bound first,
//! and only while one still unread could be kept or come before one that is.
use super::branches::{self, Branch};
use super::{Derivation, Renderer};
use crate::derivation::Measure;
use crate::grammar::RuleId;
use crate::rtoken::{RToken, WordTable};
use crate::style::Model;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

type Id = Option<u32>;

/// More than the most one rounding can add, relative to what is rounded.
const ROUNDING: f64 = 1.0 / (1u32 << 23) as f64;

/// The likelihood of a run of words, from its third word on, given the two before each.
/// Its ends are kept for the words a join puts beside them.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Segment {
    length: usize,
    first: [Id; 2],
    last: [Id; 2],
    total: f64,
    /// The sum of the sizes of those likelihoods, which bounds what rounding adds.
    size: f64,
}

struct Meter<'m> {
    table: &'m WordTable,
    dyn_words: &'m [String],
    style: &'m Model,
    weights: &'m HashMap<u64, f32>,
}

impl Meter<'_> {
    fn add(&self, sum: &mut Segment, a: Id, b: Id, c: Id) {
        let step = f64::from(self.style.step(self.weights, a, b, c));
        sum.total += step;
        sum.size += step.abs();
    }

    /// The likelihood of a whole text, with nothing before it, and its size.
    fn whole(&self, segment: &Segment) -> (f64, f64) {
        let mut sum = *segment;
        if segment.length > 0 {
            self.add(&mut sum, None, None, segment.first[0]);
        }
        if segment.length > 1 {
            self.add(&mut sum, None, segment.first[0], segment.first[1]);
        }
        (sum.total, sum.size)
    }
}

impl Measure<RToken> for Meter<'_> {
    type Out = Segment;

    fn item(&mut self, token: &RToken) -> Segment {
        let id = self.table.style_id(*token, self.dyn_words, self.style);
        Segment {
            length: 1,
            first: [id, None],
            last: [None, id],
            ..Segment::default()
        }
    }

    fn join(&mut self, left: &Segment, right: &Segment) -> Segment {
        if left.length == 0 {
            return *right;
        }
        if right.length == 0 {
            return *left;
        }
        let mut out = Segment {
            length: left.length + right.length,
            first: left.first,
            last: right.last,
            total: left.total + right.total,
            size: left.size + right.size,
        };
        if left.length == 1 {
            out.first[1] = right.first[0];
        } else {
            self.add(&mut out, left.last[0], left.last[1], right.first[0]);
        }
        if right.length == 1 {
            out.last[0] = left.last[1];
        } else {
            self.add(&mut out, left.last[1], right.first[0], right.first[1]);
        }
        out
    }
}

/// A derivation that has been read: its score, where it was found and its text.
struct Read {
    score: f32,
    at: usize,
    text: u64,
}

impl Ord for Read {
    /// The best score first, and of equal scores the one found first.
    fn cmp(&self, other: &Self) -> Ordering {
        self.score
            .total_cmp(&other.score)
            .then_with(|| other.at.cmp(&self.at))
    }
}

impl PartialOrd for Read {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Read {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Read {}

/// What is kept so far of derivations taken best first: one text each, half the beam for
/// distinct productions, and the first text that passes over a better word for the card.
struct Choice {
    cap: usize,
    /// Every derivation is taken, as a bounded or traced search reads them all.
    exhaustive: bool,
    reserved: usize,
    passing: bool,
    /// Whether each derivation passes over a better word, and how many untaken do.
    passes: Vec<bool>,
    passes_left: usize,
    taken: Vec<bool>,
    texts: HashSet<u64>,
    /// Each production found, whether it is kept, and how many untaken share it.
    branches: HashMap<Branch, usize>,
    branch_of: Vec<Option<usize>>,
    kept: Vec<bool>,
    left: Vec<usize>,
    /// How many untaken derivations have a production not kept yet, once counted.
    new_left: Option<usize>,
    first: Vec<usize>,
    rest: Vec<usize>,
}

impl Choice {
    fn new(cap: usize, found: &[Derivation], exhaustive: bool) -> Self {
        let fewest = found.iter().map(|derivation| derivation.missed).min();
        let passes: Vec<bool> = found.iter().map(|d| Some(d.missed) > fewest).collect();
        Self {
            cap,
            exhaustive,
            reserved: cap / 2,
            passing: true,
            passes_left: passes.iter().filter(|passes| **passes).count(),
            passes,
            taken: vec![false; found.len()],
            texts: HashSet::default(),
            branches: HashMap::default(),
            branch_of: vec![None; found.len()],
            kept: Vec::new(),
            left: Vec::new(),
            new_left: None,
            first: Vec::new(),
            rest: Vec::new(),
        }
    }

    fn branch(&mut self, at: usize, branch: &mut impl FnMut(usize) -> Branch) -> usize {
        if let Some(id) = self.branch_of[at] {
            return id;
        }
        let next = self.branches.len();
        let id = *self.branches.entry(branch(at)).or_insert(next);
        if id == next {
            self.kept.push(false);
            self.left.push(0);
        }
        self.branch_of[at] = Some(id);
        id
    }

    /// Take the next best derivation, and say whether one still untaken could be kept.
    fn take(&mut self, read: &Read, branch: &mut impl FnMut(usize) -> Branch) -> bool {
        let at = read.at;
        self.taken[at] = true;
        let passes = self.passes[at];
        self.passes_left -= usize::from(passes);
        if let (Some(new), Some(id)) = (self.new_left.as_mut(), self.branch_of[at]) {
            self.left[id] -= 1;
            *new -= usize::from(!self.kept[id]);
        }
        if self.texts.insert(read.text) {
            let distinct = self.reserved > 0 && {
                let id = self.branch(at, branch);
                let distinct = !self.kept[id];
                self.kept[id] = true;
                if let (true, Some(new)) = (distinct, self.new_left.as_mut()) {
                    *new -= self.left[id];
                }
                distinct
            };
            let passing = self.passing && passes;
            if distinct || passing {
                self.reserved -= usize::from(distinct);
                self.passing &= !passing;
                self.first.push(at);
            } else {
                self.rest.push(at);
            }
        }
        self.open(branch)
    }

    /// Whether a derivation not yet taken could still be kept.
    fn open(&mut self, branch: &mut impl FnMut(usize) -> Branch) -> bool {
        if self.exhaustive
            || self.first.len() + self.rest.len() < self.cap
            || self.passing && self.passes_left > 0
        {
            return true;
        }
        if self.reserved == 0 {
            return false;
        }
        let new = match self.new_left {
            Some(new) => new,
            None => {
                let mut new = 0;
                for at in 0..self.taken.len() {
                    if !self.taken[at] {
                        let id = self.branch(at, branch);
                        self.left[id] += 1;
                        new += usize::from(!self.kept[id]);
                    }
                }
                *self.new_left.insert(new)
            }
        };
        new > 0
    }

    /// The kept derivations: those with a place of their own, then the best of the rest.
    fn kept(mut self, found: Vec<Derivation>) -> Vec<Derivation> {
        self.rest
            .truncate(self.cap.saturating_sub(self.first.len()));
        let mut found: Vec<Option<Derivation>> = found.into_iter().map(Some).collect();
        self.first
            .into_iter()
            .chain(self.rest)
            .filter_map(|at| found[at].take())
            .collect()
    }
}

impl<const BOUNDED: bool> Renderer<'_, BOUNDED> {
    /// At most the beam's width, reserving representatives of ability productions
    /// through aliases and card-list wrappers, or alternatives for other values.
    /// A rule is ranked with no text around it, and what reads best alone may read worst
    /// in a sentence: every `this <noun>` beats `it` until there is something to refer to,
    /// so the best text that passes over a better word for the card keeps a place too.
    /// `opens` says where each alternative starts in `found`.
    pub(super) fn best_of_each(
        &mut self,
        rule: RuleId,
        found: Vec<Derivation>,
        opens: &[usize],
    ) -> Vec<Derivation> {
        if found.len() <= self.cap {
            return found;
        }
        self.work.cuts += 1;
        self.truncated = true;
        // Bounded searches charge the original logical work. A trace must observe each
        // rule even if a subtree was seen earlier. Both read every derivation.
        let exhaustive = BOUNDED || crate::print_trace::active();
        let bounds = if exhaustive {
            vec![f64::INFINITY; found.len()]
        } else {
            self.bounds(&found)
        };
        let mut order: Vec<usize> = (0..found.len()).collect();
        order.sort_by(|a, b| bounds[*b].total_cmp(&bounds[*a]));
        let mut unread = order.into_iter().peekable();
        let mut ready: BinaryHeap<Read> = BinaryHeap::new();
        let mut choice = Choice::new(self.cap, &found, exhaustive);
        loop {
            // A read derivation is next once no unread one can reach its score.
            let settled = match (ready.peek(), unread.peek()) {
                (Some(top), Some(at)) => f64::from(top.score) > bounds[*at],
                (Some(_), None) => true,
                (None, _) => false,
            };
            if settled && let Some(read) = ready.pop() {
                let mut branch = |at: usize| {
                    let alternative = opens.partition_point(|open| *open <= at);
                    let cache = (!exhaustive).then_some(&mut self.branches);
                    let (branch, nodes) =
                        branches::of(self.grammar, rule, alternative, &found[at], cache);
                    self.work.branch_nodes += nodes;
                    branch
                };
                if !choice.take(&read, &mut branch) {
                    break;
                }
            } else if let Some(at) = unread.next() {
                let (score, text) = self.score_one(&found[at]);
                debug_assert!(f64::from(score) <= bounds[at], "a score passed its bound");
                ready.push(Read { score, at, text });
            } else {
                break;
            }
        }
        choice.kept(found)
    }

    /// The most each derivation can score, whatever rules its text breaks.
    fn bounds(&mut self, found: &[Derivation]) -> Vec<f64> {
        let mut shared = std::mem::take(&mut self.segments);
        let mut meter = Meter {
            table: &self.grammar.word_table,
            dyn_words: &self.dyn_words,
            style: self.style,
            weights: self.style.print_weights(self.use_default_weights()),
        };
        let bounds = found
            .iter()
            .map(|derivation| {
                let segment = derivation.tokens.measured(&mut shared, &mut meter);
                let (text, size) = meter.whole(&segment);
                let sum = text + f64::from(self.weight_of_choices(derivation));
                let slack = segment.length as f64 * size + 2.0 * (sum.abs() + 1.0);
                sum + slack * ROUNDING
            })
            .collect();
        // Parts are known by where they are, which holds only while `found` does.
        shared.clear();
        self.segments = shared;
        bounds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::engine;
    use std::sync::Arc;

    /// A small deterministic source of choices.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % sides as u64) as usize
        }
    }

    /// Words Oracle uses often, and some that break style rules together.
    const WORDS: [&str; 24] = [
        "target", "creature", "you", "the", "a", "until", "end", "of", "turn", "gets", "draw",
        "card", "gain", "gains", "may", "this", "and", "with", "equal", "damage", "deals", "each",
        "counter", "have",
    ];

    fn tokens() -> Vec<(RToken, u64)> {
        let table = &engine().grammar.word_table;
        let mut tokens: Vec<_> = WORDS
            .iter()
            .filter_map(|word| table.ids.get(*word))
            .map(|id| (RToken::Word(*id), table.word_flags[*id as usize]))
            .collect();
        tokens.extend([
            (RToken::Mark('.'), crate::style::mark_flags('.')),
            (RToken::Mark(','), crate::style::mark_flags(',')),
            (RToken::Number(2), 0),
            (RToken::SelfName(0), crate::style::F_SELF_NAME),
        ]);
        tokens
    }

    /// Derivations that share parts the way a join's products do.
    fn derivations(dice: &mut Dice, count: usize) -> Vec<Derivation> {
        let tokens = tokens();
        let mut pool: Vec<Derivation> = (0..6).map(|_| Derivation::default()).collect();
        let mut found = Vec::new();
        while found.len() < count {
            let mut next = pool[dice.roll(pool.len())].clone();
            match dice.roll(4) {
                0 => {
                    let (token, flags) = tokens[dice.roll(tokens.len())];
                    next.append_literal_token(token, flags);
                }
                1 => {
                    let run: Vec<_> = (0..=dice.roll(4))
                        .map(|_| tokens[dice.roll(tokens.len())])
                        .collect();
                    let flags = run.iter().fold(0, |flags, (_, more)| flags | more);
                    let run: Arc<[RToken]> = run.iter().map(|(token, _)| *token).collect();
                    next.append_literal(&run, flags);
                }
                _ => {
                    let piece = &pool[dice.roll(pool.len())];
                    // Doubling a part again and again would grow a text without end.
                    if next.length + piece.length <= 60 {
                        next = next.then(piece, 0);
                    }
                }
            }
            if dice.roll(3) == 0 {
                next.preferred += dice.roll(2) as u32;
                next.missed += dice.roll(3) as u32;
            }
            let at = dice.roll(pool.len());
            pool[at] = next.clone();
            if dice.roll(2) == 0 {
                next.references = found.len() as u32;
                found.push(next);
            }
        }
        found
    }

    #[test]
    fn a_cut_keeps_what_reading_everything_keeps() {
        let grammar = &engine().grammar;
        let style = engine().style_model();
        let rule = grammar
            .rules
            .iter()
            .position(|rule| rule.ty.is_none())
            .unwrap() as RuleId;
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        let (mut lazy_read, mut all_read) = (0, 0);
        for round in 0..400 {
            let cap = 1 + dice.roll(8);
            let count = cap + 1 + dice.roll(40);
            let found = derivations(&mut dice, count);
            let mut opens = vec![0];
            for _ in 0..dice.roll(12) {
                opens.push(opens[opens.len() - 1] + dice.roll(5));
            }
            let mut renderer = Renderer::new(grammar, style, cap, vec!["Creature".into()]);
            let bounds = renderer.bounds(&found);
            for (derivation, bound) in found.iter().zip(&bounds) {
                let (score, _) = renderer.score_one(derivation);
                assert!(
                    f64::from(score) <= *bound,
                    "round {round}: {score} > {bound}"
                );
            }
            let ids = |kept: Vec<Derivation>| -> Vec<u32> {
                kept.iter()
                    .map(|derivation| derivation.references)
                    .collect()
            };
            let mut lazy = Renderer::new(grammar, style, cap, vec!["Creature".into()]);
            let kept = ids(lazy.best_of_each(rule, found.clone(), &opens));
            let mut whole = Renderer::new(grammar, style, cap, vec!["Creature".into()]);
            let (all, _) =
                crate::print_trace::record(|| ids(whole.best_of_each(rule, found.clone(), &opens)));
            assert_eq!(kept, all, "round {round}, beam {cap} of {count}");
            assert_eq!(whole.work.ranked, count as u64);
            lazy_read += lazy.work.ranked;
            all_read += whole.work.ranked;
        }
        assert!(lazy_read < all_read, "{lazy_read} of {all_read}");
    }
}
