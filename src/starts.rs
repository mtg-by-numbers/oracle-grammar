//! Which alternatives can start at a token. A rule with thousands of alternatives tries
//! only those whose first token is the one in front of it, as a table compiled when the
//! grammar loads. Left recursion is refused, so rules depending on the rules that start
//! them form no cycle, and one pass in dependency order solves every FIRST set.
use crate::grammar::{Class, Rule, RuleId, Sym};
use crate::tokens::Token;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::sync::Arc;

const LOWER: usize = 0;
const UPPER: usize = 1;
const NUMBER: usize = 2;
const MARK: usize = 3;
const SELF_NAME: usize = 4;
const NEWLINE: usize = 5;
const END: usize = 6;
const MELD_NAME: usize = 7;
const CLASSES: usize = 8;
/// An alternative that can derive nothing starts at any token, or at none.
const EVERY_CLASS: u8 = u8::MAX;

/// Thresholds for choosing per-rule lookup structure.
const SMALL_LIMIT: usize = 8;
const DENSE_THRESHOLD: usize = 64;
/// A FIRST set with more keys answers membership from a bitset.
const SCAN_LIMIT: usize = 16;
/// The candidate lists of a rule with one alternative.
const ONLY: &[u32] = &[0];
const NONE: &[u32] = &[];

/// The token at a position, as a table reads it.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    key: Option<u32>,
    class: usize,
}

/// A terminal that produces no binding, with the same token keys as FIRST.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PlainTerminal {
    Named { key: u32, numeral: Option<u32> },
    Class(usize),
}

impl PlainTerminal {
    pub(crate) fn matches(self, look: Look) -> bool {
        match self {
            Self::Named { key, numeral } => look
                .key
                .is_some_and(|found| found == key || Some(found) == numeral),
            Self::Class(class) => look.class == class,
        }
    }
}

/// The tokens some rule starts with: terminals by key, and open classes as a mask.
#[derive(Debug, Default)]
struct Set {
    keys: Vec<u32>,
    open: u8,
    /// Membership by key when the set is too large to scan.
    bits: Option<Box<[u64]>>,
}

impl Set {
    /// Order the keys without repeats. A large set orders them through its
    /// bitset, which costs a pass over the keys and not a sort.
    fn seal(mut self) -> Self {
        if self.keys.len() <= SCAN_LIMIT {
            self.keys.sort_unstable();
            self.keys.dedup();
            return self;
        }
        let last = self.keys.iter().max().map_or(0, |&key| key as usize);
        let mut bits = vec![0u64; last / 64 + 1];
        for &key in &self.keys {
            bits[key as usize / 64] |= 1 << (key % 64);
        }
        self.keys.clear();
        for (base, &word) in (0u32..).step_by(64).zip(&bits) {
            let mut word = word;
            while word != 0 {
                self.keys.push(base + word.trailing_zeros());
                word &= word - 1;
            }
        }
        if self.keys.len() > SCAN_LIMIT {
            self.bits = Some(bits.into_boxed_slice());
        }
        self
    }

    fn admits(&self, look: Look) -> bool {
        if self.open & (1 << look.class) != 0 {
            return true;
        }
        let Some(key) = look.key else {
            return false;
        };
        match &self.bits {
            Some(bits) => bits
                .get(key as usize / 64)
                .is_some_and(|word| word >> (key % 64) & 1 != 0),
            None => self.keys.contains(&key),
        }
    }
}

#[derive(Debug, Default)]
enum Lookup {
    #[default]
    Empty,
    /// Tiny rules: cache-friendly linear scan beats binary search and hashing.
    Small(Box<[(u32, u32)]>),
    /// Medium rules: O(1) FxHashMap lookup.
    Map(HashMap<u32, u32>),
    /// Large hub rules: direct array indexed by key, pre-filled with open-class fallback.
    Dense(Box<[u32]>),
}

/// One rule's alternatives by the token they can start at.
#[derive(Debug)]
enum Table {
    /// The only alternative starts wherever its rule does, or anywhere if it can derive
    /// nothing. A wrapper shares its child's set.
    Single {
        set: Arc<Set>,
        every: bool,
    },
    Many(Many),
}

/// Alternatives by the token they can start at, each list in grammar order.
#[derive(Debug, Default)]
struct Many {
    named: Lookup,
    /// For each class, the list for a token no alternative names.
    open: [u32; CLASSES],
    /// Many keys share one list, so each distinct list is held once.
    lists: Vec<Box<[u32]>>,
}

#[derive(Debug, Default)]
pub struct Starts {
    words: HashMap<String, u32>,
    numbers: HashMap<u32, u32>,
    marks: HashMap<char, u32>,
    /// The class of each key.
    classes: Vec<u8>,
    tables: Vec<Table>,
}

/// The keys a group of alternatives starts with: a rule's set, or their own.
enum Start<'a> {
    Shared(&'a Set),
    Owned(Vec<u32>),
}

impl Start<'_> {
    fn keys(&self) -> &[u32] {
        match self {
            Self::Shared(set) => &set.keys,
            Self::Owned(keys) => keys,
        }
    }
}

/// Two ascending lists as one, without repeats.
fn merge(left: impl Iterator<Item = u32>, right: &[u32], out: &mut Vec<u32>) {
    let mut right = right.iter().copied().peekable();
    for item in left {
        while let Some(next) = right.next_if(|next| *next < item) {
            out.push(next);
        }
        right.next_if_eq(&item);
        out.push(item);
    }
    out.extend(right);
}

fn class_mask(class: Class) -> u8 {
    match class {
        Class::Number => 1 << NUMBER,
        Class::Word => 1 << LOWER | 1 << UPPER,
        Class::Capitalized => 1 << UPPER,
        Class::SelfName | Class::SelfFullName => 1 << SELF_NAME,
        Class::Newline => 1 << NEWLINE,
        Class::MeldName => 1 << MELD_NAME,
    }
}

fn word_class(word: &str) -> usize {
    if word.starts_with(char::is_uppercase) {
        UPPER
    } else {
        LOWER
    }
}

impl Starts {
    fn new_key(&mut self, class: usize) -> u32 {
        let key = u32::try_from(self.classes.len()).unwrap_or(u32::MAX);
        self.classes.push(u8::try_from(class).unwrap_or(0));
        key
    }

    pub(crate) fn plain_terminal(&mut self, sym: &Sym) -> Option<PlainTerminal> {
        match sym {
            Sym::Word(word) => {
                if !self.words.contains_key(word) {
                    let key = self.new_key(word_class(word));
                    self.words.insert(word.clone(), key);
                }
                let numeral = crate::tokens::literal_number(word).map(|number| {
                    if !self.numbers.contains_key(&number) {
                        let key = self.new_key(NUMBER);
                        self.numbers.insert(number, key);
                    }
                    self.numbers[&number]
                });
                Some(PlainTerminal::Named {
                    key: self.words[word],
                    numeral,
                })
            }
            Sym::Mark(mark) => {
                if !self.marks.contains_key(mark) {
                    let key = self.new_key(MARK);
                    self.marks.insert(*mark, key);
                }
                Some(PlainTerminal::Named {
                    key: self.marks[mark],
                    numeral: None,
                })
            }
            Sym::Class(Class::SelfName) => Some(PlainTerminal::Class(SELF_NAME)),
            Sym::Class(Class::Newline) => Some(PlainTerminal::Class(NEWLINE)),
            Sym::Class(_) | Sym::Rule(_) => None,
        }
    }

    /// The tokens an alternative starts with, and whether it can derive nothing.
    fn leading(
        &mut self,
        syms: &[Sym],
        nullable: &[bool],
        sets: &[Option<Arc<Set>>],
    ) -> (Vec<u32>, u8, bool) {
        let (mut keys, mut open) = (Vec::new(), 0);
        for sym in syms {
            match sym {
                Sym::Class(class) => open |= class_mask(*class),
                Sym::Rule(rule) => {
                    if let Some(set) = &sets[*rule as usize] {
                        keys.extend_from_slice(&set.keys);
                        open |= set.open;
                    }
                    if nullable[*rule as usize] {
                        continue;
                    }
                }
                terminal => {
                    if let Some(PlainTerminal::Named { key, numeral }) =
                        self.plain_terminal(terminal)
                    {
                        keys.push(key);
                        keys.extend(numeral);
                    }
                }
            }
            return (keys, open, false);
        }
        (keys, open, true)
    }

    /// Solve `rule` after the rules that start it.
    fn solve(
        &mut self,
        rule: RuleId,
        rules: &[Rule],
        nullable: &[bool],
        sets: &mut [Option<Arc<Set>>],
    ) {
        if sets[rule as usize].is_some() {
            return;
        }
        if let [only] = rules[rule as usize].alternatives.as_slice()
            && let Some(&Sym::Rule(child)) = only.syms.first()
            && !nullable[child as usize]
        {
            self.solve(child, rules, nullable, sets);
            sets[rule as usize] = sets[child as usize].clone();
            return;
        }
        let mut set = Set::default();
        // Alternatives starting with the same rule add its set once.
        let mut added: HashSet<*const Set> = HashSet::default();
        for alternative in &rules[rule as usize].alternatives {
            for sym in &alternative.syms {
                let Sym::Rule(child) = sym else { break };
                self.solve(*child, rules, nullable, sets);
                if !nullable[*child as usize] {
                    break;
                }
            }
            if let Some(&Sym::Rule(child)) = alternative.syms.first()
                && !nullable[child as usize]
                && let Some(first) = &sets[child as usize]
            {
                if added.insert(Arc::as_ptr(first)) {
                    set.keys.extend_from_slice(&first.keys);
                    set.open |= first.open;
                }
                continue;
            }
            let (keys, open, _) = self.leading(&alternative.syms, nullable, sets);
            set.keys.extend(keys);
            set.open |= open;
        }
        sets[rule as usize] = Some(Arc::new(set.seal()));
    }

    fn table(
        &mut self,
        id: usize,
        rule: &Rule,
        nullable: &[bool],
        sets: &[Option<Arc<Set>>],
    ) -> Table {
        if rule.alternatives.len() == 1
            && let Some(set) = &sets[id]
        {
            return Table::Single {
                set: Arc::clone(set),
                every: nullable[id],
            };
        }
        Table::Many(self.many(rule, nullable, sets))
    }

    fn many(&mut self, rule: &Rule, nullable: &[bool], sets: &[Option<Arc<Set>>]) -> Many {
        // Alternatives that start with the same rule share its keys, so each
        // distinct key list is expanded once, as a group of alternatives.
        let mut groups: Vec<(Start<'_>, Vec<u32>)> = Vec::new();
        let mut shared: HashMap<*const Set, usize> = HashMap::default();
        let mut open: [Vec<u32>; CLASSES] = Default::default();
        for (index, alternative) in (0u32..).zip(&rule.alternatives) {
            let first = match alternative.syms.first() {
                Some(Sym::Rule(child)) if !nullable[*child as usize] => {
                    sets[*child as usize].as_ref()
                }
                _ => None,
            };
            let mask = match first {
                Some(set) => {
                    let group = *shared.entry(Arc::as_ptr(set)).or_insert_with(|| {
                        groups.push((Start::Shared(set), Vec::new()));
                        groups.len() - 1
                    });
                    groups[group].1.push(index);
                    set.open
                }
                None => {
                    let (mut keys, mask, empty) = self.leading(&alternative.syms, nullable, sets);
                    keys.sort_unstable();
                    keys.dedup();
                    groups.push((Start::Owned(keys), vec![index]));
                    if empty { EVERY_CLASS } else { mask }
                }
            };
            for (class, list) in open.iter_mut().enumerate() {
                if mask & (1 << class) != 0 {
                    list.push(index);
                }
            }
        }
        // Every (key, group) pair, in key order and then group order.
        let mut packed: Vec<u64> = Vec::new();
        for (group, (start, _)) in (0u64..).zip(&groups) {
            packed.extend(start.keys().iter().map(|&key| u64::from(key) << 32 | group));
        }
        packed.sort_unstable();
        let mut table = Many::default();
        let mut held: HashMap<Box<[u32]>, u32> = HashMap::default();
        let mut intern = |list: &[u32], lists: &mut Vec<Box<[u32]>>| -> u32 {
            if let Some(&id) = held.get(list) {
                return id;
            }
            let id = u32::try_from(lists.len()).unwrap_or(u32::MAX);
            lists.push(list.into());
            held.insert(list.into(), id);
            id
        };
        for (class, list) in open.iter().enumerate() {
            table.open[class] = intern(list, &mut table.lists);
        }
        // A key named by one group has that group's list, whatever the key.
        let mut alone: HashMap<(usize, u8), u32> = HashMap::default();
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        let (mut named_by, mut list) = (Vec::new(), Vec::new());
        let group = |pair: &u64| *pair as u32 as usize;
        for run in packed.chunk_by(|left, right| left >> 32 == right >> 32) {
            let key = (run[0] >> 32) as u32;
            let class = self.classes[key as usize];
            let fallback = &open[usize::from(class)];
            let id = if let [only] = run {
                *alone.entry((group(only), class)).or_insert_with(|| {
                    list.clear();
                    merge(groups[group(only)].1.iter().copied(), fallback, &mut list);
                    intern(&list, &mut table.lists)
                })
            } else {
                named_by.clear();
                for pair in run {
                    named_by.extend_from_slice(&groups[group(pair)].1);
                }
                named_by.sort_unstable();
                named_by.dedup();
                list.clear();
                merge(named_by.iter().copied(), fallback, &mut list);
                intern(&list, &mut table.lists)
            };
            pairs.push((key, id));
        }
        table.named = if pairs.is_empty() {
            Lookup::Empty
        } else if pairs.len() <= SMALL_LIMIT {
            Lookup::Small(pairs.into_boxed_slice())
        } else if pairs.len() <= DENSE_THRESHOLD {
            Lookup::Map(pairs.into_iter().collect())
        } else {
            let mut dense: Vec<u32> = self
                .classes
                .iter()
                .map(|&c| table.open[usize::from(c)])
                .collect();
            for (key, list_id) in pairs {
                if let Some(slot) = dense.get_mut(key as usize) {
                    *slot = list_id;
                }
            }
            Lookup::Dense(dense.into_boxed_slice())
        };
        table
    }

    pub fn build(rules: &[Rule], nullable: &[bool]) -> Self {
        let mut starts = Self::default();
        let mut sets = vec![None; rules.len()];
        for rule in 0..rules.len() {
            starts.solve(
                u32::try_from(rule).unwrap_or(u32::MAX),
                rules,
                nullable,
                &mut sets,
            );
        }
        // Build tables only after all keys exist in `starts.classes`.
        starts.tables = rules
            .iter()
            .enumerate()
            .map(|(id, rule)| starts.table(id, rule, nullable, &sets))
            .collect();
        starts
    }

    /// How a table reads this token, or the end of the text.
    pub fn look(&self, token: Option<&Token>) -> Look {
        match token {
            None => Look {
                key: None,
                class: END,
            },
            Some(Token::Word(word)) => Look {
                key: self.words.get(word).copied(),
                class: word_class(word),
            },
            Some(Token::Number(number) | Token::Grouped(number)) => Look {
                key: self.numbers.get(number).copied(),
                class: NUMBER,
            },
            Some(Token::Mark(mark)) => Look {
                key: self.marks.get(mark).copied(),
                class: MARK,
            },
            Some(Token::SelfName(_)) => Look {
                key: None,
                class: SELF_NAME,
            },
            Some(Token::MeldName(_)) => Look {
                key: None,
                class: MELD_NAME,
            },
            Some(Token::Newline) => Look {
                key: None,
                class: NEWLINE,
            },
        }
    }

    /// The alternatives of `rule` that can start at this token, in grammar order.
    #[inline]
    pub fn candidates(&self, rule: RuleId, look: Look) -> &[u32] {
        let table = match &self.tables[rule as usize] {
            Table::Single { set, every } => {
                return if *every || set.admits(look) {
                    ONLY
                } else {
                    NONE
                };
            }
            Table::Many(table) => table,
        };
        let list = match (look.key, &table.named) {
            (Some(key), Lookup::Dense(dense)) => dense
                .get(key as usize)
                .copied()
                .unwrap_or(table.open[look.class]),
            (Some(key), Lookup::Small(pairs)) => pairs
                .iter()
                .find_map(|&(k, v)| (k == key).then_some(v))
                .unwrap_or(table.open[look.class]),
            (Some(key), Lookup::Map(map)) => {
                map.get(&key).copied().unwrap_or(table.open[look.class])
            }
            _ => table.open[look.class],
        };
        &table.lists[list as usize]
    }
}
