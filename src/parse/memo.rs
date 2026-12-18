//! Within-face parse and bind memoization shared across repeated reparses of
//! candidate texts for the same card face (such as `verified_whole` and
//! `check_round_trip`).
//!
//! Each cached rule entry records the exact starting offset `at` and the exact
//! observed token window `[at..end_ex)` (plus whether EOF was inspected),
//! referencing a stored token buffer by index so lookups compare exact tokens
//! without copying. Exact `at` guarantees every `{"$sym": ..., "at": at}` node
//! is identical with zero rewriting. Conservative step and relative-depth bounds
//! preserve resource limits and `print_trace::parse_work` safety headroom.
//!
//! Per-ability binding and post-bind validation/canonicalization caches collapse
//! Cartesian products of ambiguous multi-ability parses and share bound results
//! across candidate wordings whose lexical `at` offsets have already been bound away.
use super::Readings;
use crate::grammar::RuleId;
use crate::model::value::Value;
use crate::tokens::Token;
use rustc_hash::FxHashMap as HashMap;
use std::rc::Rc;

const MAX_PER_KEY: usize = 24;
const MAX_TOTAL_ENTRIES: usize = 16_384;
const MAX_ABILITY_ENTRIES: usize = 2048;
const MAX_CANONICAL_ENTRIES: usize = 512;

#[derive(Clone)]
pub(crate) struct CachedRule {
    pub(crate) text_id: u32,
    pub(crate) end_ex: u32,
    pub(crate) read_eof: bool,
    pub(super) readings: Readings,
    pub(crate) steps: u64,
    pub(crate) rel_depth: u16,
    pub(crate) furthest: u32,
    /// The disabled-rule set the readings were computed under.
    pub(crate) scope: u64,
}

type AbilityCacheEntry = (Value, Result<Rc<Value>, String>);
type CanonicalCacheEntry = (Value, Result<Value, String>);

#[derive(Default)]
pub struct ParseMemo {
    card_name: Option<String>,
    grammar: String,
    pub(super) values: Option<super::arena::Arena>,
    pub(crate) texts: Vec<Vec<Token>>,
    /// Keyed by `(u64::from(rule) << 32) | (at as u64)`.
    pub(crate) entries: HashMap<u64, Vec<CachedRule>>,
    rule_bloom: u64,
    at_bloom: u64,
    pub(crate) total_entries: usize,
    /// Per-ability binding results keyed by digest and source/attachment context.
    abilities: HashMap<(u128, u8), Vec<AbilityCacheEntry>>,
    ability_count: usize,
    /// Cached post-`bind_surface` validate + canonicalize results (independent of `at`).
    canonical: HashMap<u128, Vec<CanonicalCacheEntry>>,
    canonical_count: usize,
}

#[inline]
pub(crate) fn shared_key(rule: RuleId, at: usize) -> u64 {
    (u64::from(rule) << 32) | (at as u64)
}

/// A stable identity for a set of disabled rules; the empty set and no set share 0.
pub(crate) fn rule_set_scope(off: &super::RuleSet) -> u64 {
    let mut rules: Vec<RuleId> = off.iter().copied().collect();
    rules.sort_unstable();
    rules.iter().fold(0, |scope, rule| {
        (scope ^ u64::from(*rule).wrapping_add(0x9e37_79b9_7f4a_7c15))
            .wrapping_mul(0x0100_0000_01b3)
            .rotate_left(17)
    })
}

#[inline]
fn bit(v: usize) -> u64 {
    1u64 << (v & 63)
}

impl ParseMemo {
    pub(super) fn align_grammar(&mut self, grammar: &str, arena: &super::arena::Arena) {
        if self.grammar != grammar
            || self
                .values
                .as_ref()
                .is_some_and(|values| !values.shares_constants(arena))
        {
            let name = self.card_name.take();
            *self = Self::default();
            self.card_name = name;
            self.grammar.push_str(grammar);
        } else if self
            .values
            .as_ref()
            .is_some_and(super::arena::Arena::nears_limit)
        {
            self.clear_recognition();
        }
    }

    fn clear_recognition(&mut self) {
        self.values = None;
        self.texts.clear();
        self.entries.clear();
        self.rule_bloom = 0;
        self.at_bloom = 0;
        self.total_entries = 0;
    }

    pub(crate) fn align(&mut self, name: &str) {
        if self.card_name.as_deref() != Some(name) {
            self.clear_recognition();
            self.abilities.clear();
            self.ability_count = 0;
            self.canonical.clear();
            self.canonical_count = 0;
            self.card_name = Some(name.to_string());
        }
    }

    #[inline]
    pub(crate) fn lookup(
        &self,
        rule: RuleId,
        at: usize,
        tokens: &[Token],
        scope: u64,
        budget_steps: u64,
        budget_depth: usize,
    ) -> Option<&CachedRule> {
        if (self.rule_bloom & bit(rule as usize)) == 0 || (self.at_bloom & bit(at)) == 0 {
            return None;
        }
        let list = self.entries.get(&shared_key(rule, at))?;
        for entry in list {
            let end_ex = entry.end_ex as usize;
            if entry.scope != scope
                || end_ex > tokens.len()
                || (entry.read_eof && end_ex != tokens.len())
                || entry.steps > budget_steps
                || usize::from(entry.rel_depth) > budget_depth
            {
                continue;
            }
            let Some(prev) = self.texts.get(entry.text_id as usize) else {
                continue;
            };
            if end_ex > at && prev[end_ex - 1] != tokens[end_ex - 1] {
                continue;
            }
            if tokens[at..end_ex] == prev[at..end_ex] {
                return Some(entry);
            }
        }
        None
    }

    pub(crate) fn insert(
        &mut self,
        rule: RuleId,
        at: usize,
        tokens: &[Token],
        entry: CachedRule,
    ) -> bool {
        if self.total_entries >= MAX_TOTAL_ENTRIES {
            return false;
        }
        let list = self.entries.entry(shared_key(rule, at)).or_default();
        if list.len() >= MAX_PER_KEY {
            return false;
        }
        let end_ex = entry.end_ex as usize;
        for existing in list.iter() {
            if existing.scope == entry.scope
                && existing.end_ex == entry.end_ex
                && existing.read_eof == entry.read_eof
                && let Some(prev) = self.texts.get(existing.text_id as usize)
                && tokens[at..end_ex] == prev[at..end_ex]
            {
                return false;
            }
        }
        self.rule_bloom |= bit(rule as usize);
        self.at_bloom |= bit(at);
        list.push(entry);
        self.total_entries += 1;
        true
    }

    pub(crate) fn get_ability(
        &self,
        digest: u128,
        context: u8,
        value: &Value,
    ) -> Option<&Result<Rc<Value>, String>> {
        self.abilities
            .get(&(digest, context))?
            .iter()
            .find_map(|(k, res)| (k == value).then_some(res))
    }

    pub(crate) fn insert_ability(
        &mut self,
        digest: u128,
        context: u8,
        value: Value,
        res: Result<Rc<Value>, String>,
    ) {
        if self.ability_count >= MAX_ABILITY_ENTRIES {
            return;
        }
        let list = self.abilities.entry((digest, context)).or_default();
        if list.len() < 4 && !list.iter().any(|(k, _)| k == &value) {
            list.push((value, res));
            self.ability_count += 1;
        }
    }

    pub(crate) fn get_canonical(
        &self,
        digest: u128,
        value: &Value,
    ) -> Option<&Result<Value, String>> {
        self.canonical
            .get(&digest)?
            .iter()
            .find_map(|(k, res)| (k == value).then_some(res))
    }

    pub(crate) fn insert_canonical(
        &mut self,
        digest: u128,
        value: Value,
        res: Result<Value, String>,
    ) {
        if self.canonical_count >= MAX_CANONICAL_ENTRIES {
            return;
        }
        let list = self.canonical.entry(digest).or_default();
        if list.len() < 4 && !list.iter().any(|(k, _)| k == &value) {
            list.push((value, res));
            self.canonical_count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(scope: u64) -> CachedRule {
        CachedRule {
            text_id: 0,
            end_ex: 2,
            read_eof: false,
            readings: Rc::new(Vec::new()),
            steps: 16,
            rel_depth: 1,
            furthest: 2,
            scope,
        }
    }

    #[test]
    fn disabled_rule_sets_have_order_free_scopes_and_empty_is_unscoped() {
        let forward: super::super::RuleSet = [3, 9, 27].into_iter().collect();
        let backward: super::super::RuleSet = [27, 9, 3].into_iter().collect();
        let other: super::super::RuleSet = [3, 9].into_iter().collect();
        assert_eq!(rule_set_scope(&forward), rule_set_scope(&backward));
        assert_ne!(rule_set_scope(&forward), rule_set_scope(&other));
        assert_eq!(rule_set_scope(&super::super::RuleSet::default()), 0);
    }

    #[test]
    fn memo_entries_serve_only_parses_under_the_same_disabled_rules() {
        let tokens = vec![Token::Word("draw".into()), Token::Word("a".into())];
        let mut memo = ParseMemo::default();
        memo.texts.push(tokens.clone());
        assert!(memo.insert(5, 0, &tokens, entry(41)));
        assert!(memo.lookup(5, 0, &tokens, 41, 1_000, 64).is_some());
        assert!(memo.lookup(5, 0, &tokens, 0, 1_000, 64).is_none());
        assert!(memo.insert(5, 0, &tokens, entry(0)));
        assert!(memo.lookup(5, 0, &tokens, 0, 1_000, 64).is_some());
    }
}
