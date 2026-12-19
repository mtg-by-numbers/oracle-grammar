//! One way to print a value, held as what was built and not as text. Printing joins far
//! more often than it reads, so a join here is constant time, and the tree can say what
//! the text means by filling the same patterns the parser fills, with no search.
use crate::grammar::{Grammar, RuleId};
use crate::model::value::Value;
use crate::pattern::Bindings;
use crate::rtoken::RToken;
use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

/// A sequence joined in constant time.
#[derive(Debug, Clone)]
pub struct Rope<T>(Option<Rc<Knot<T>>>);

#[derive(Debug)]
enum Knot<T> {
    Leaf(T),
    Chunk(Arc<[T]>),
    Join(Rope<T>, Rope<T>),
    /// A rope and one item after it: one allocation where a leaf and a join take two.
    Push(Rope<T>, T),
    /// A rope and a shared run after it.
    Extend(Rope<T>, Arc<[T]>),
}

/// What a run of items comes to, joined from the parts of the run.
pub(crate) trait Measure<T> {
    type Out: Copy + Default;
    fn item(&mut self, item: &T) -> Self::Out;
    /// What `left` then `right` comes to. The default is of no items.
    fn join(&mut self, left: &Self::Out, right: &Self::Out) -> Self::Out;
}

/// What is left to read of a rope, in order.
enum Pending<'a, T> {
    Rope(&'a Rope<T>),
    Item(&'a T),
    Items(&'a [T]),
}

impl<T> Default for Rope<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Clone> Rope<T> {
    pub fn leaf(item: T) -> Self {
        Self(Some(Rc::new(Knot::Leaf(item))))
    }

    pub(crate) fn chunk(items: Arc<[T]>) -> Self {
        if items.is_empty() {
            Self(None)
        } else {
            Self(Some(Rc::new(Knot::Chunk(items))))
        }
    }

    pub fn join(&self, other: &Self) -> Self {
        match (&self.0, &other.0) {
            (None, _) => other.clone(),
            (_, None) => self.clone(),
            _ => Self(Some(Rc::new(Knot::Join(self.clone(), other.clone())))),
        }
    }

    /// This rope with `item` after it.
    pub fn push(&self, item: T) -> Self {
        match &self.0 {
            None => Self::leaf(item),
            Some(_) => Self(Some(Rc::new(Knot::Push(self.clone(), item)))),
        }
    }

    /// This rope with the shared run `items` after it.
    pub(crate) fn extend(&self, items: &Arc<[T]>) -> Self {
        match &self.0 {
            _ if items.is_empty() => self.clone(),
            None => Self::chunk(Arc::clone(items)),
            Some(_) => Self(Some(Rc::new(Knot::Extend(self.clone(), Arc::clone(items))))),
        }
    }

    /// Append the items in order into `out` without allocating a new output vector.
    pub fn items_into(&self, out: &mut Vec<T>) {
        out.clear();
        let mut stack = smallvec::SmallVec::<[Pending<'_, T>; 32]>::new();
        stack.push(Pending::Rope(self));
        while let Some(pending) = stack.pop() {
            let knot = match pending {
                Pending::Item(item) => {
                    out.push(item.clone());
                    continue;
                }
                Pending::Items(items) => {
                    out.extend_from_slice(items);
                    continue;
                }
                Pending::Rope(Self(knot)) => knot.as_deref(),
            };
            match knot {
                None => {}
                Some(Knot::Leaf(item)) => out.push(item.clone()),
                Some(Knot::Chunk(items)) => out.extend_from_slice(items),
                Some(Knot::Join(left, right)) => {
                    stack.push(Pending::Rope(right));
                    stack.push(Pending::Rope(left));
                }
                Some(Knot::Push(left, item)) => {
                    stack.push(Pending::Item(item));
                    stack.push(Pending::Rope(left));
                }
                Some(Knot::Extend(left, items)) => {
                    stack.push(Pending::Items(items));
                    stack.push(Pending::Rope(left));
                }
            }
        }
    }

    /// What the items come to. `shared` holds what each joined part came to, by where it
    /// is, so a part that many ropes share is measured once. Every rope measured with one
    /// `shared` must live until it is cleared.
    pub(crate) fn measured<M: Measure<T>>(
        &self,
        shared: &mut rustc_hash::FxHashMap<usize, M::Out>,
        measure: &mut M,
    ) -> M::Out {
        let Some(knot) = &self.0 else {
            return M::Out::default();
        };
        let run = |measure: &mut M, start: M::Out, items: &[T]| {
            items.iter().fold(start, |sum, item| {
                let item = measure.item(item);
                measure.join(&sum, &item)
            })
        };
        match &**knot {
            Knot::Leaf(item) => measure.item(item),
            Knot::Chunk(items) => run(measure, M::Out::default(), items),
            Knot::Join(left, right) => {
                let left = left.measured_part(shared, measure);
                let right = right.measured_part(shared, measure);
                measure.join(&left, &right)
            }
            Knot::Push(left, item) => {
                let left = left.measured_part(shared, measure);
                let item = measure.item(item);
                measure.join(&left, &item)
            }
            Knot::Extend(left, items) => {
                let left = left.measured_part(shared, measure);
                run(measure, left, items)
            }
        }
    }

    /// [`Self::measured`], from `shared` where this part was measured before. A part of
    /// one item or one run is measured again: looking it up costs as much.
    fn measured_part<M: Measure<T>>(
        &self,
        shared: &mut rustc_hash::FxHashMap<usize, M::Out>,
        measure: &mut M,
    ) -> M::Out {
        let at = match self.0.as_deref() {
            None | Some(Knot::Leaf(_) | Knot::Chunk(_)) => return self.measured(shared, measure),
            Some(knot) => std::ptr::from_ref(knot).addr(),
        };
        if let Some(known) = shared.get(&at) {
            return *known;
        }
        let out = self.measured(shared, measure);
        shared.insert(at, out);
        out
    }

    /// The items in order.
    pub fn items(&self) -> Vec<T> {
        let mut out = Vec::new();
        self.items_into(&mut out);
        out
    }
}

/// A child of a production: the symbol it fills, and the tokens before it.
#[derive(Debug, Clone)]
pub struct Kid {
    pub sym: usize,
    pub offset: usize,
    pub node: Rc<Node>,
}

/// What a derivation built.
#[derive(Debug)]
pub enum Node {
    /// A token class carrying a value.
    Value(Value),
    /// A rule with a pattern, and the children that fill it.
    Rule {
        rule: RuleId,
        alternative: usize,
        kids: Vec<Kid>,
    },
}

impl Node {
    /// The value the parser builds for this tree, when it starts at token `at`.
    pub fn fill(&self, grammar: &Grammar, at: usize) -> Result<Rc<Value>, String> {
        let Self::Rule {
            rule,
            alternative,
            kids,
        } = self
        else {
            let Self::Value(value) = self else {
                return Err("not a value".into());
            };
            return Ok(Rc::new(value.clone()));
        };
        let definition = &grammar.rules[*rule as usize];
        let holes = &definition.alternatives[*alternative].holes;
        let mut filled = Vec::with_capacity(kids.len());
        for kid in kids {
            filled.push((kid.sym, kid.node.fill(grammar, at + kid.offset)?));
        }
        let Some(pattern) = &definition.sem else {
            return Err("a pass-through rule built a node".into());
        };
        let mut bindings = Bindings::new();
        for (sym, value) in &filled {
            if let Some(hole) = &holes[*sym] {
                bindings.insert(hole, Cow::Borrowed(&**value));
            }
        }
        Ok(Rc::new(pattern.fill(&bindings, at)?))
    }
}

/// One text for a value, the named productions it used, and what it built.
#[derive(Debug, Clone, Default)]
pub struct Derivation {
    pub(crate) tokens: Rope<RToken>,
    /// Each rule used, with the alternative taken.
    pub productions: Rope<(RuleId, usize)>,
    /// How many `@prefer`red alternatives it took.
    pub preferred: u32,
    /// How many of its references to the card pass over the card's best word for itself.
    pub missed: u32,
    /// How well the best word for the card it says names the card.
    pub word: u32,
    /// How many references to the card it holds whose word has been weighed.
    pub references: u32,
    /// How many tokens it holds.
    pub length: usize,
    /// Bitmask of style-rule trigger tokens present in `tokens`.
    pub(crate) style_flags: u64,
    /// Bitset of matched key steps when the card's key has at most 128 entries.
    pub(crate) key_bits: [u64; 2],
    /// The children so far of a production being walked.
    pub kids: Rope<Kid>,
    /// What this finished derivation built, when it built anything.
    pub node: Option<Rc<Node>>,
}

impl Derivation {
    pub(crate) fn token(token: RToken, flags: u64, value: Option<Value>) -> Self {
        Self {
            tokens: Rope::leaf(token),
            length: 1,
            style_flags: flags,
            node: value.map(|value| Rc::new(Node::Value(value))),
            ..Self::default()
        }
    }

    /// Append a static literal token run in place (never carries a semantic `Node`).
    #[inline]
    pub(crate) fn append_literal(&mut self, run: &Arc<[RToken]>, flags: u64) {
        let len = run.len();
        self.tokens = self.tokens.extend(run);
        self.length += len;
        self.style_flags |= flags;
        self.node = None;
    }

    /// Append one literal token in place.
    #[inline]
    pub(crate) fn append_literal_token(&mut self, token: RToken, flags: u64) {
        self.tokens = self.tokens.push(token);
        self.length += 1;
        self.style_flags |= flags;
        self.node = None;
    }

    /// Append one token (optionally with a semantic `Node`) in place.
    #[inline]
    pub(crate) fn append_token(
        &mut self,
        token: RToken,
        flags: u64,
        sym: usize,
        node: Option<Rc<Node>>,
    ) {
        if let Some(node) = node {
            self.kids = self.kids.push(Kid {
                sym,
                offset: self.length,
                node,
            });
        }
        self.tokens = self.tokens.push(token);
        self.length += 1;
        self.style_flags |= flags;
        self.node = None;
    }

    /// Add `piece`, as the symbol at index `sym`, to this production so far.
    pub fn then(&self, piece: &Self, sym: usize) -> Self {
        let kids = match &piece.node {
            Some(node) => self.kids.push(Kid {
                sym,
                offset: self.length,
                node: Rc::clone(node),
            }),
            None => self.kids.clone(),
        };
        Self {
            tokens: self.tokens.join(&piece.tokens),
            productions: self.productions.join(&piece.productions),
            preferred: self.preferred + piece.preferred,
            missed: self.missed + piece.missed,
            word: self.word.max(piece.word),
            references: self.references + piece.references,
            length: self.length + piece.length,
            style_flags: self.style_flags | piece.style_flags,
            key_bits: [
                self.key_bits[0] | piece.key_bits[0],
                self.key_bits[1] | piece.key_bits[1],
            ],
            kids,
            node: None,
        }
    }

    /// Close a production with a pattern over the children gathered.
    pub fn close(&mut self, rule: RuleId, alternative: usize) {
        self.node = Some(Rc::new(Node::Rule {
            rule,
            alternative,
            kids: self.kids.items(),
        }));
        self.kids = Rope::default();
    }
}

#[cfg(test)]
mod tests {
    use super::Rope;
    use std::sync::Arc;

    /// Every way to add to a rope keeps the items in order, whatever came before.
    #[test]
    fn every_append_keeps_the_order() {
        let run: Arc<[u32]> = Arc::from([3, 4, 5]);
        let empty: Arc<[u32]> = Arc::from([]);
        let left = Rope::default().push(1).push(2).extend(&run);
        let right = Rope::default().extend(&run).push(6).extend(&empty);
        assert_eq!(left.items(), [1, 2, 3, 4, 5]);
        assert_eq!(right.items(), [3, 4, 5, 6]);
        let joined = left.join(&right).push(7).join(&Rope::default());
        assert_eq!(joined.items(), [1, 2, 3, 4, 5, 3, 4, 5, 6, 7]);
        assert_eq!(left.items(), [1, 2, 3, 4, 5]);
        assert!(Rope::<u32>::default().extend(&empty).items().is_empty());
    }
}
