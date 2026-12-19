use super::{Bindings, Pattern, UnifyCtx, bind};
use crate::model::value::Value;
use std::borrow::Cow;

/// The solutions so far of a pattern matched part by part, in order. One solution is
/// carried without a list until a part splits it: most parts are literals or holes,
/// which keep or drop it in place.
pub(super) struct Carried<'p, 'v> {
    only: Option<Bindings<'p, 'v>>,
    many: Vec<Bindings<'p, 'v>>,
}

impl<'p, 'v> Carried<'p, 'v> {
    pub(super) fn new(bindings: Bindings<'p, 'v>) -> Self {
        Self {
            only: Some(bindings),
            many: Vec::new(),
        }
    }

    /// Match one more part, and say whether any solution is left.
    pub(super) fn step(
        &mut self,
        pattern: &'p Pattern,
        part: &'v Value,
        ctx: Option<UnifyCtx<'p>>,
    ) -> bool {
        let Some(one) = self.only.take() else {
            let held = std::mem::take(&mut self.many).into_iter();
            self.many = held
                .flat_map(|b| pattern.unify_with(part, b, ctx))
                .collect();
            return !self.many.is_empty();
        };
        match pattern {
            Pattern::Value(expected) => self.only = (expected == part).then_some(one),
            Pattern::Hole(hole, _) => self.only = bind(hole, Cow::Borrowed(part), one),
            _ => {
                let mut found = pattern.unify_with(part, one, ctx);
                if found.len() != 1 {
                    self.many = found;
                    return !self.many.is_empty();
                }
                self.only = found.pop();
            }
        }
        self.only.is_some()
    }

    pub(super) fn finish(self) -> Vec<Bindings<'p, 'v>> {
        match self.only {
            Some(one) => vec![one],
            None => self.many,
        }
    }
}
