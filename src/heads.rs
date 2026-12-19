//! Which rules can print a value, found from the value. Every `@sem` pattern sits in one
//! discrimination tree, the term index theorem provers use, where a hole matches any
//! subtree. A lookup returns a superset of the patterns that unify, and walking up from
//! those through the pass-through rules gives the alternatives worth trying. Work then
//! follows the matches and not the size of the grammar. An alternative left out could
//! only have failed, so leaving it out changes no derivation and no order.
use crate::grammar::{Grammar, Rule, RuleId, Sym};
use crate::list_shapes::ListShapes;
use crate::model::value::{Map, Number, Value};
use crate::pattern::root_shapes::{self, Shape};
use crate::pattern::{Item, Pattern};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use smallvec::SmallVec;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_NET_ID: AtomicU64 = AtomicU64::new(1);
const REACH_CACHE_CAP: usize = 32_768;
/// The most distinct candidate sets whose walk up is kept per thread.
const WALK_CACHE_CAP: usize = 8_192;
/// A net and the candidates a value reaches in it.
type WalkKey = (u64, Vec<RuleId>);

thread_local! {
    static REACH_CACHE: RefCell<HashMap<(u64, u128, bool), Rc<Reach>>> =
        RefCell::new(HashMap::default());
    /// The walk up from each candidate set, since many values share one.
    static WALK_CACHE: RefCell<HashMap<WalkKey, Rc<Walked>>> =
        RefCell::new(HashMap::default());
}

/// A pattern's path stops here, and whatever is left is for `unify` to decide. Sharing a
/// long prefix is rare enough that this bounds the tree without widening lookups.
const MOST_STEPS: usize = 192;
/// Tags in the low bits of a step.
const TAG_BITS: u32 = 3;
const STRING: u32 = 0;
const KEY: u32 = 1;
const OBJECT: u32 = 2;
const LIST: u32 = 3;
const NUMBER: u32 = 4;
const OTHER: u32 = 5;
/// A step no pattern takes.
const UNSEEN: u32 = u32::MAX;
const NONE: u32 = u32::MAX;

/// What a value reaches.
#[derive(Debug, Default)]
pub struct Reach {
    /// The rules whose own pattern can fit, before walking up.
    pub fits: Vec<RuleId>,
    walked: Rc<Walked>,
}

/// What walking up from some rules reaches.
#[derive(Debug, Default)]
struct Walked {
    rules: HashSet<RuleId>,
    /// The alternatives of each pass-through rule reached, in grammar order.
    alternatives: HashMap<RuleId, Vec<u32>>,
}

impl Walked {
    fn visit(&mut self, start: Vec<RuleId>, parents: &[Vec<(RuleId, u32)>]) {
        let mut stack = start;
        while let Some(rule) = stack.pop() {
            if !self.rules.insert(rule) {
                continue;
            }
            for (parent, alternative) in &parents[rule as usize] {
                let list = self.alternatives.entry(*parent).or_default();
                if list.is_empty() {
                    stack.push(*parent);
                }
                list.push(*alternative);
            }
        }
    }
}

/// The discrimination tree, and the edges to walk up.
#[derive(Debug, Default)]
pub struct Net {
    id: u64,
    strings: HashMap<String, u32>,
    numbers: HashMap<Number, u32>,
    edges: HashMap<(u32, u32), u32>,
    /// For each node, where a hole leads.
    holes: Vec<u32>,
    /// Array patterns with a variable-length middle, by the node that reads them.
    lists: HashMap<u32, Vec<(ListHead, u32)>>,
    /// The rules whose path ends at a node.
    ends: HashMap<u32, Vec<RuleId>>,
    /// For each rule, the pass-through alternatives that start with it.
    parents: Vec<Vec<(RuleId, u32)>>,
    /// What every value reaches: rules that take any shape, and their parents.
    always: Walked,
    /// Rules starting with a function that fits only some root shapes.
    shaped: Shaped,
    /// Previously discovered during lookup, still needed by reuse receipts.
    inverse_dependencies: Vec<RuleId>,
}

/// Rules whose pattern starts with a function, by the root shapes they can fit.
#[derive(Debug, Default)]
struct Shaped {
    rules: HashMap<Shape, Vec<RuleId>>,
    /// Every one of them, for a value that carries `$sym`.
    all: Vec<RuleId>,
}

impl Shaped {
    fn of(&self, value: &Value) -> &[RuleId] {
        match root_shapes::of_value(value) {
            None => &self.all,
            Some(shape) => self.rules.get(&shape).map_or(&[], Vec::as_slice),
        }
    }
}

/// One step of a path through a value.
enum Step {
    Exact(u32),
    Hole,
    List(ListHead),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ListHead {
    min_len: usize,
    first_kind: Option<u32>,
    last_kind: Option<u32>,
}

fn tagged(tag: u32, payload: u32) -> u32 {
    payload << TAG_BITS | tag
}

fn other(value: &Value) -> u32 {
    tagged(
        OTHER,
        match value {
            Value::Null => 0,
            Value::Bool(false) => 1,
            _ => 2,
        },
    )
}

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX >> TAG_BITS)
}

/// A value in preorder, with where each subtree ends so a hole can skip it.
#[derive(Debug, Default)]
struct Flat {
    steps: Vec<u32>,
    after: Vec<u32>,
    list_kinds: SmallVec<[(usize, [u32; 2]); 8]>,
}

impl Net {
    fn intern(table: &mut HashMap<String, u32>, text: &str) -> u32 {
        if let Some(id) = table.get(text) {
            return *id;
        }
        let id = count(table.len());
        table.insert(text.to_string(), id);
        id
    }

    fn value_path(&mut self, value: &Value, out: &mut Vec<Step>) {
        match value {
            Value::String(text) => {
                let id = Self::intern(&mut self.strings, text);
                out.push(Step::Exact(tagged(STRING, id)));
            }
            Value::Number(number) => {
                let next = count(self.numbers.len());
                let id = *self.numbers.entry(*number).or_insert(next);
                out.push(Step::Exact(tagged(NUMBER, id)));
            }
            Value::Array(items) => {
                out.push(Step::Exact(tagged(LIST, count(items.len()))));
                items.iter().for_each(|item| self.value_path(item, out));
            }
            Value::Object(object) => {
                out.push(Step::Exact(tagged(OBJECT, count(object.len()))));
                for (name, item) in object.sorted() {
                    let id = Self::intern(&mut self.strings, name);
                    out.push(Step::Exact(tagged(KEY, id)));
                    self.value_path(item, out);
                }
            }
            scalar => out.push(Step::Exact(other(scalar))),
        }
    }

    fn pattern_path(&mut self, pattern: &Pattern, out: &mut Vec<Step>) {
        match pattern {
            Pattern::Value(value) => self.value_path(value, out),
            Pattern::Hole(..) | Pattern::Symbol(..) => out.push(Step::Hole),
            Pattern::Object(fields) => {
                out.push(Step::Exact(tagged(OBJECT, count(fields.len()))));
                let mut fields: Vec<&(String, Pattern)> = fields.iter().collect();
                fields.sort_unstable_by_key(|(name, _)| name);
                for (name, inner) in fields {
                    let id = Self::intern(&mut self.strings, name);
                    out.push(Step::Exact(tagged(KEY, id)));
                    self.pattern_path(inner, out);
                }
            }
            Pattern::List(pieces) => {
                let exact = pieces.iter().all(|piece| matches!(piece, Item::One(_)));
                if !exact {
                    out.push(Step::List(ListHead {
                        min_len: pieces
                            .iter()
                            .filter(|piece| matches!(piece, Item::One(_)))
                            .count(),
                        first_kind: self.fixed_kind(pieces.first()),
                        last_kind: self.fixed_kind(pieces.last()),
                    }));
                    return;
                }
                out.push(Step::Exact(tagged(LIST, count(pieces.len()))));
                for piece in pieces {
                    if let Item::One(inner) = piece {
                        self.pattern_path(inner, out);
                    }
                }
            }
        }
    }

    fn fixed_kind(&mut self, piece: Option<&Item>) -> Option<u32> {
        let Some(Item::One(pattern)) = piece else {
            return None;
        };
        let text = match pattern {
            Pattern::Value(value) => value.get("kind")?.as_str()?,
            Pattern::Object(fields) => fields.iter().find_map(|(field, kind)| match kind {
                Pattern::Value(value) if field == "kind" => value.as_str(),
                _ => None,
            })?,
            _ => return None,
        };
        Some(Self::intern(&mut self.strings, text))
    }

    fn insert(&mut self, rule: RuleId, path: &[Step]) {
        let mut node = 0;
        for step in path.iter().take(MOST_STEPS) {
            node = match step {
                Step::Hole => {
                    if self.holes[node as usize] == NONE {
                        self.holes[node as usize] = count(self.holes.len());
                        self.holes.push(NONE);
                    }
                    self.holes[node as usize]
                }
                Step::Exact(exact) => match self.edges.get(&(node, *exact)) {
                    Some(next) => *next,
                    None => {
                        let next = count(self.holes.len());
                        self.holes.push(NONE);
                        self.edges.insert((node, *exact), next);
                        next
                    }
                },
                Step::List(head) => {
                    let edges = self.lists.entry(node).or_default();
                    if let Some((_, next)) = edges.iter().find(|(existing, _)| existing == head) {
                        *next
                    } else {
                        let next = count(self.holes.len());
                        self.holes.push(NONE);
                        edges.push((*head, next));
                        next
                    }
                }
            };
        }
        self.ends.entry(node).or_default().push(rule);
    }

    pub fn build(rules: &[Rule]) -> Self {
        Self::with_inverses(rules, |_| None, None)
    }

    /// Index every rule's pattern, and the print inverse `inverse` gives it.
    pub(crate) fn with_inverses<'p>(
        rules: &[Rule],
        inverse: impl Fn(RuleId) -> Option<&'p Pattern>,
        shapes: Option<&ListShapes>,
    ) -> Self {
        let mut net = Self {
            id: NEXT_NET_ID.fetch_add(1, Ordering::Relaxed),
            holes: vec![NONE],
            parents: vec![Vec::new(); rules.len()],
            ..Self::default()
        };
        let mut seeds = Vec::new();
        for (id, rule) in (0u32..).zip(rules) {
            match &rule.sem {
                Some(pattern) => {
                    let mut path = Vec::new();
                    net.pattern_path(pattern, &mut path);
                    if matches!(path.first(), Some(Step::Hole)) {
                        match root_shapes::of_pattern(pattern) {
                            Some(mut shapes) => {
                                shapes.sort_unstable();
                                shapes.dedup();
                                for shape in shapes {
                                    net.shaped.rules.entry(shape).or_default().push(id);
                                }
                                net.shaped.all.push(id);
                            }
                            None => seeds.push(id),
                        }
                    } else {
                        net.insert(id, &path);
                    }
                    if let Some(inverse) = inverse(id) {
                        let mut path = Vec::new();
                        net.pattern_path(inverse, &mut path);
                        net.insert(id, &path);
                    }
                }
                None => {
                    for (index, alternative) in (0u32..).zip(&rule.alternatives) {
                        match alternative.syms.first() {
                            Some(Sym::Rule(child)) => {
                                net.parents[*child as usize].push((id, index));
                            }
                            Some(_) => {
                                net.always.alternatives.entry(id).or_default().push(index);
                                seeds.push(id);
                            }
                            None => {}
                        }
                    }
                }
            }
        }
        let parents = std::mem::take(&mut net.parents);
        net.always.visit(seeds, &parents);
        // An inverse indexed by a root hole is a candidate for every
        // value unless a list constraint can exclude it. Keep the original
        // fits in the index for diagnostics, but walk its parents only once.
        if let Some(shapes) = shapes
            && let Some(wildcards) = net.ends.get(&net.holes[0])
        {
            let fixed: Vec<_> = wildcards
                .iter()
                .copied()
                .filter(|id| !net.always.rules.contains(id) && shapes.unrestricted(*id))
                .collect();
            let mut dependencies = Walked::default();
            dependencies.visit(fixed.clone(), &parents);
            net.inverse_dependencies.extend(dependencies.rules);
            net.always.visit(fixed, &parents);
        }
        net.parents = parents;
        for list in net.always.alternatives.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        net
    }

    fn flatten(&self, value: &Value, flat: &mut Flat) {
        let at = flat.steps.len();
        flat.steps.push(UNSEEN);
        flat.after.push(0);
        match value {
            Value::String(text) => {
                if let Some(id) = self.strings.get(text.as_str()) {
                    flat.steps[at] = tagged(STRING, *id);
                }
            }
            Value::Number(number) => {
                if let Some(id) = self.numbers.get(number) {
                    flat.steps[at] = tagged(NUMBER, *id);
                }
            }
            Value::Array(items) => {
                flat.steps[at] = tagged(LIST, count(items.len()));
                if !self.lists.is_empty()
                    && let (Some(first), Some(last)) = (items.first(), items.last())
                {
                    let kind = |item: &Value| {
                        item.get("kind")
                            .and_then(Value::as_str)
                            .and_then(|kind| self.strings.get(kind))
                            .copied()
                            .unwrap_or(UNSEEN)
                    };
                    let ends = [kind(first), kind(last)];
                    if ends != [UNSEEN; 2] {
                        flat.list_kinds.push((at, ends));
                    }
                }
                items.iter().for_each(|item| self.flatten(item, flat));
            }
            Value::Object(object) => {
                flat.steps[at] = tagged(OBJECT, count(object.len()));
                for (name, item) in object.sorted() {
                    let key = self.strings.get(name.as_str());
                    let step = key.map_or(UNSEEN, |id| tagged(KEY, *id));
                    flat.steps.push(step);
                    flat.after.push(count(flat.steps.len()));
                    self.flatten(item, flat);
                }
            }
            scalar => flat.steps[at] = other(scalar),
        }
        flat.after[at] = count(flat.steps.len());
    }

    fn walk(&self, node: u32, at: usize, flat: &Flat, found: &mut Vec<RuleId>) {
        if let Some(rules) = self.ends.get(&node) {
            found.extend_from_slice(rules);
        }
        let Some(step) = flat.steps.get(at) else {
            return;
        };
        let hole = self.holes[node as usize];
        if hole != NONE {
            self.walk(hole, flat.after[at] as usize, flat, found);
        }
        if let Some(next) = self.edges.get(&(node, *step)) {
            self.walk(*next, at + 1, flat, found);
        }
        if step & ((1 << TAG_BITS) - 1) == LIST
            && let Some(edges) = self.lists.get(&node)
        {
            let len = (step >> TAG_BITS) as usize;
            let [first, last] = flat
                .list_kinds
                .binary_search_by_key(&at, |(position, _)| *position)
                .map_or([UNSEEN; 2], |idx| flat.list_kinds[idx].1);
            for (head, next) in edges {
                if len >= head.min_len
                    && head.first_kind.is_none_or(|kind| kind == first)
                    && head.last_kind.is_none_or(|kind| kind == last)
                {
                    self.walk(*next, flat.after[at] as usize, flat, found);
                }
            }
        }
    }

    /// The rules that can print `value`, and the alternatives that lead to them.
    fn reach(&self, value: &Value, shapes: Option<&ListShapes>) -> Reach {
        let mut flat = Flat::default();
        self.flatten(value, &mut flat);
        let mut found = Vec::new();
        self.walk(0, 0, &flat, &mut found);
        // Keep all seeds for provenance, including rules ruled out by a
        // child's list shape. Frontier diagnostics need the original index.
        let fits = found.clone();
        if let (Some(shapes), Some(items)) = (shapes, value.as_array()) {
            shapes.filter_candidates(&mut found, items);
        }
        found.extend_from_slice(self.shaped.of(value));
        found.retain(|rule| !self.always.rules.contains(rule));
        found.sort_unstable();
        found.dedup();
        let walked = if self.id == 0 {
            Rc::new(self.walk_up(found))
        } else {
            WALK_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                let key = (self.id, found);
                if let Some(hit) = cache.get(&key) {
                    return Rc::clone(hit);
                }
                let walked = Rc::new(self.walk_up(key.1.clone()));
                if cache.len() >= WALK_CACHE_CAP {
                    cache.clear();
                }
                cache.insert(key, Rc::clone(&walked));
                walked
            })
        };
        Reach { fits, walked }
    }

    /// The rules and pass-through alternatives above some candidates.
    fn walk_up(&self, found: Vec<RuleId>) -> Walked {
        let mut walked = Walked::default();
        walked.visit(found, &self.parents);
        // Merge fixed alternatives once per parent, even when hundreds of
        // different matching children lead to the same choice.
        for (rule, list) in &mut walked.alternatives {
            if let Some(fixed) = self.always.alternatives.get(rule) {
                list.extend_from_slice(fixed);
            }
            list.sort_unstable();
            list.dedup();
        }
        walked
    }

    /// A reuse receipt must include the parents of filtered seeds too.
    /// Only trace recording pays for the additional dependency walk.
    fn trace(&self, value: &Value, reach: &Reach, filtered: bool) {
        if !crate::print_trace::active() {
            return;
        }
        crate::print_trace::lookup(
            value,
            reach
                .walked
                .rules
                .iter()
                .chain(&reach.fits)
                .chain(&self.inverse_dependencies),
        );
        let mut pending = Vec::new();
        if filtered {
            // Match the unfiltered walk: only initial seeds exclude the
            // always-reachable set. Their parents may belong to both sets.
            pending.extend(
                reach
                    .fits
                    .iter()
                    .copied()
                    .filter(|id| !self.always.rules.contains(id)),
            );
        }
        // A rule the value's root shape rules out is still a dependency, as
        // it was when every value was offered it.
        pending.extend_from_slice(&self.shaped.all);
        let mut seen = HashSet::default();
        while let Some(id) = pending.pop() {
            if reach.walked.rules.contains(&id) || !seen.insert(id) {
                continue;
            }
            crate::print_trace::rule(id);
            pending.extend(self.parents[id as usize].iter().map(|(parent, _)| *parent));
        }
    }

    /// Whether `rule` can print a value with this reach.
    pub fn reaches(&self, reach: &Reach, rule: RuleId) -> bool {
        reach.walked.rules.contains(&rule) || self.always.rules.contains(&rule)
    }

    /// The alternatives of a pass-through rule worth trying, in grammar order.
    pub fn alternatives<'a>(&'a self, reach: &'a Reach, rule: RuleId) -> &'a [u32] {
        reach
            .walked
            .alternatives
            .get(&rule)
            .or_else(|| self.always.alternatives.get(&rule))
            .map_or(&[], Vec::as_slice)
    }
}

/// A digest of a value, wide enough that two values sharing one can be ignored: a text
/// printed from a mistaken match would still have to read back as the value it was for.
#[derive(Debug, Clone, Copy)]
struct Digest(u64, u64);

impl Default for Digest {
    fn default() -> Self {
        Self(0x243f_6a88_85a3_08d3, 0x1319_8a2e_0370_7344)
    }
}

impl Digest {
    fn word(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
        self.1 = (self.1 ^ word)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(29);
    }

    fn key(self) -> u128 {
        u128::from(self.0) << 64 | u128::from(self.1)
    }

    fn digest(&mut self, key: u128) {
        self.word(key as u64);
        self.word((key >> 64) as u64);
    }
}

impl Hasher for Digest {
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, left) = bytes.as_chunks::<8>();
        for chunk in chunks {
            self.word(u64::from_le_bytes(*chunk));
        }
        let mut last = [0; 8];
        last[..left.len()].copy_from_slice(left);
        self.word(u64::from_le_bytes(last) ^ (bytes.len() as u64) << 56);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Distinct values under small numbers, each with what it reaches, so a memo key costs
/// one digest per value and not a serialization per call. Equal values written in another
/// field order may get two numbers, which costs one more lookup.
#[derive(Debug, Default)]
pub struct Values {
    ids: HashMap<(u128, bool), u32>,
    reaches: Vec<Rc<Reach>>,
    digests: Digests,
}

/// The most records whose digests are kept at once.
const MOST_DIGESTS: usize = 1 << 16;

/// Each record's digest, made from its fields' digests, so a value printed again, or one
/// inside it, costs one lookup and not a walk over everything under it. A record is known
/// by where its shared fields are, and each entry holds a clone of them: no other record
/// can be put at that place while the entry stands, and fields that are shared are never
/// changed in place.
#[derive(Debug, Default)]
struct Digests(HashMap<usize, (u128, Map<String, Value>)>);

impl Digests {
    fn of(&mut self, value: &Value) -> u128 {
        let mut state = Digest::default();
        match value {
            Value::Null => state.word(1),
            Value::Bool(flag) => state.word(2 + u64::from(*flag)),
            Value::Number(number) => number.hash(&mut state),
            Value::String(text) => state.write(text.as_bytes()),
            Value::Array(items) => {
                state.word(4 + ((items.len() as u64) << 8));
                for item in items {
                    state.digest(self.of(item));
                }
            }
            Value::Object(object) => {
                let place = object
                    .iter()
                    .next()
                    .map(|(name, _)| std::ptr::from_ref(name).addr());
                if let Some((known, _)) = place.and_then(|place| self.0.get(&place)) {
                    return *known;
                }
                state.word(5 + ((object.len() as u64) << 8));
                for (name, item) in object {
                    state.write(name.as_bytes());
                    state.digest(self.of(item));
                }
                if let Some(place) = place {
                    if self.0.len() >= MOST_DIGESTS {
                        self.0.clear();
                    }
                    self.0.insert(place, (state.key(), object.clone()));
                }
            }
        }
        state.key()
    }
}

impl Values {
    /// The number of a value, and what it reaches.
    pub fn id(&mut self, net: &Net, value: &Value) -> (u32, Rc<Reach>) {
        self.lookup(net, value, None)
    }

    pub(crate) fn guided_id(&mut self, grammar: &Grammar, value: &Value) -> (u32, Rc<Reach>) {
        let shapes = value.is_array().then_some(&grammar.list_shapes);
        self.lookup(&grammar.net, value, shapes)
    }

    fn lookup(
        &mut self,
        net: &Net,
        value: &Value,
        shapes: Option<&ListShapes>,
    ) -> (u32, Rc<Reach>) {
        let key = self.digests.of(value);
        let filtered = shapes.is_some();
        let id = *self.ids.entry((key, filtered)).or_insert_with(|| {
            let reach = if net.id != 0 {
                REACH_CACHE.with(|cell| {
                    let mut cache = cell.borrow_mut();
                    if let Some(hit) = cache.get(&(net.id, key, filtered)) {
                        return Rc::clone(hit);
                    }
                    let computed = Rc::new(net.reach(value, shapes));
                    if cache.len() >= REACH_CACHE_CAP {
                        cache.clear();
                    }
                    cache.insert((net.id, key, filtered), Rc::clone(&computed));
                    computed
                })
            } else {
                Rc::new(net.reach(value, shapes))
            };
            net.trace(value, &reach, filtered);
            self.reaches.push(reach);
            count(self.reaches.len() - 1)
        });
        (id, Rc::clone(&self.reaches[id as usize]))
    }
}

pub(crate) fn value_digest(value: &Value) -> u128 {
    let mut state = Digest::default();
    digest(value, &mut state);
    state.key()
}

fn digest(value: &Value, state: &mut Digest) {
    match value {
        Value::Null => state.word(1),
        Value::Bool(flag) => state.word(2 + u64::from(*flag)),
        Value::Number(number) => number.hash(state),
        Value::String(text) => state.write(text.as_bytes()),
        Value::Array(items) => {
            state.word(4 + ((items.len() as u64) << 8));
            items.iter().for_each(|item| digest(item, state));
        }
        Value::Object(object) => {
            state.word(5 + ((object.len() as u64) << 8));
            for (name, item) in object {
                state.write(name.as_bytes());
                digest(item, state);
            }
        }
    }
}
