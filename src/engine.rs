//! The whole pipeline for one card, in both directions.
use crate::bind;
use crate::grammar::{self, Grammar, Sym};
use crate::model::value::{Value, node};
use crate::model::{canonical, ir::Ability, validate};
use crate::parse::{Counters, Limits, Parser, RuleSet};
use crate::render::Renderer;
use crate::style::Model;
use crate::tokens::{self, Names};

mod card;
#[cfg(feature = "compiled-grammar")]
mod compiled;
#[cfg(test)]
mod spell_neighbors_tests;
pub use card::{
    AdventureReturnType, CardInputContext, CardNote, CardReading, LayoutReminder, ParsedCard,
    PrintedPowerToughness, PrintedStat, StationAnimationBox,
};
/// Empty native characteristics for source-context discovery without inventing stats.
pub fn empty_card_characteristics() -> crate::model::ir::Characteristics {
    card::station::empty_characteristics()
}
mod ability_joins;
mod presentation;
mod print_audit;
mod printing;
#[cfg(feature = "cli")]
pub mod rule_usage;
pub(crate) mod spell_paragraphs;
mod stickers;
mod vocabulary_hint;
pub use printing::Enumerated;
pub use vocabulary_hint::VocabularyHint;

pub mod diagnostics;

/// A reading, with the mined rules behind each of its abilities.
pub type Audited = (Value, Vec<Vec<String>>);

const LEXICAL: &str = include_str!("../grammar/lexical.ebnf");
/// How often each rule spells the corpus, from `print-order`. Stale names do nothing.
const PRINT_MODEL: &str = include_str!("../grammar/print-model.txt");
const PRINT_WEIGHTS: &str = include_str!("../grammar/print-weights.txt");

// Development hot-loads syntax. Portable release binaries explicitly embed it.
macro_rules! syntax_module {
    ($name:literal, $path:literal) => {{
        #[cfg(feature = "embedded-grammar")]
        const TEXT: Option<&str> = Some(include_str!(concat!("../grammar/", $path)));
        #[cfg(not(feature = "embedded-grammar"))]
        const TEXT: Option<&str> = None;
        ($name, $path, TEXT)
    }};
}
const SYNTAX_MODULES: &[(&str, &str, Option<&str>)] = &[
    syntax_module!("templates", "syntax/templates.ebnf"),
    syntax_module!("card", "syntax/card.ebnf"),
    syntax_module!("card_notes", "syntax/card_notes.ebnf"),
    syntax_module!("card_names", "syntax/card_names.ebnf"),
    syntax_module!("card_specific", "syntax/card_specific.ebnf"),
    syntax_module!("physical_actions", "syntax/physical_actions.ebnf"),
    syntax_module!("dungeon_actions", "syntax/dungeon_actions.ebnf"),
    syntax_module!("actions", "syntax/actions.ebnf"),
    syntax_module!("mana", "syntax/mana.ebnf"),
    syntax_module!("exchange", "syntax/exchange.ebnf"),
    syntax_module!("action_reminders", "syntax/action_reminders.ebnf"),
    syntax_module!("conditions", "syntax/conditions.ebnf"),
    syntax_module!("continuous", "syntax/continuous.ebnf"),
    syntax_module!("animation_types", "syntax/animation_types.ebnf"),
    syntax_module!("costs", "syntax/costs.ebnf"),
    syntax_module!("cost_reminders", "syntax/cost_reminders.ebnf"),
    syntax_module!("copy_next", "syntax/copy_next.ebnf"),
    syntax_module!("copy_entry", "syntax/copy_entry.ebnf"),
    syntax_module!("defender", "syntax/defender.ebnf"),
    syntax_module!("library", "syntax/library.ebnf"),
    syntax_module!("land_mana", "syntax/land_mana.ebnf"),
    syntax_module!("mechanics", "syntax/mechanics.ebnf"),
    syntax_module!("replacements", "syntax/replacements.ebnf"),
    syntax_module!("effects", "syntax/effects.ebnf"),
    syntax_module!("energy", "syntax/energy.ebnf"),
    syntax_module!("events", "syntax/events.ebnf"),
    syntax_module!("keywords", "syntax/keywords.ebnf"),
    syntax_module!("keyword_actions", "syntax/keyword_actions.ebnf"),
    syntax_module!("cost_branches", "syntax/cost_branches.ebnf"),
    syntax_module!("cost_continuations", "syntax/cost_continuations.ebnf"),
    syntax_module!("face_cost_reminders", "syntax/face_cost_reminders.ebnf"),
    syntax_module!("labels", "syntax/labels.ebnf"),
    syntax_module!("reminder_groups", "syntax/reminder_groups.ebnf"),
    syntax_module!("reminders", "syntax/reminders.ebnf"),
    syntax_module!("players", "syntax/players.ebnf"),
    syntax_module!("mined", "syntax/mined.ebnf"),
    syntax_module!("tail", "tail/mined.ebnf"),
    syntax_module!("nouns", "syntax/nouns.ebnf"),
    syntax_module!("numbers", "syntax/numbers.ebnf"),
    syntax_module!("sagas", "syntax/sagas.ebnf"),
    syntax_module!("tokens", "syntax/tokens.ebnf"),
    syntax_module!("quoted", "syntax/quoted.ebnf"),
    syntax_module!("comparisons", "syntax/comparisons.ebnf"),
    syntax_module!("votes", "syntax/votes.ebnf"),
    // Names a set adds, one a line. See docs/adding-a-set.md.
    syntax_module!("lexicon/ability-words", "lexicon/ability-words.txt"),
    syntax_module!("lexicon/card-names", "lexicon/card-names.txt"),
    syntax_module!("lexicon/counters", "lexicon/counters.txt"),
    syntax_module!("lexicon/flavor-words", "lexicon/flavor-words.txt"),
    syntax_module!("lexicon/subtypes", "lexicon/subtypes.txt"),
    syntax_module!("lexicon/token-names", "lexicon/token-names.txt"),
    syntax_module!("lexicon/vote-words", "lexicon/vote-words.txt"),
];

/// A module a prior snapshot may lack: its rules were then in other modules.
fn added_later(module: &str) -> bool {
    module == "syntax/templates.ebnf" || module.starts_with("lexicon/")
}

fn read_module(path: &str) -> Result<String, String> {
    if std::env::var_os("ORACLE_GRAMMAR_DIR").is_none()
        && let Some((_, _, Some(text))) = SYNTAX_MODULES.iter().find(|(_, p, _)| *p == path)
    {
        return Ok((*text).to_owned());
    }
    let root = std::env::var_os("ORACLE_GRAMMAR_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("grammar"));
    read_module_from(&root, path)
}

fn read_module_from(root: &std::path::Path, module: &str) -> Result<String, String> {
    let path = root.join(module);
    match std::fs::read_to_string(&path) {
        Ok(source) => Ok(source),
        // Prior snapshots used only inline semantics. Missing definitions in
        // a newer grammar still fail at the first template invocation.
        Err(e) if added_later(module) && e.kind() == std::io::ErrorKind::NotFound => {
            Ok(String::new())
        }
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Read one declared syntax module from the current grammar input directory.
pub fn module_source(name: &str) -> Result<String, String> {
    let (_, path, _) = SYNTAX_MODULES
        .iter()
        .find(|(module, _, _)| *module == name)
        .ok_or_else(|| format!("unknown syntax module {name}"))?;
    read_module(path)
}

fn syntax(replaced: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    let mut modules = Vec::new();
    for (name, path, _) in SYNTAX_MODULES {
        let text = match replaced.iter().rev().find(|(module, _)| module == name) {
            Some((_, text)) => text.clone(),
            None => read_module(path)?,
        };
        // Preserve the exact module sequence and fingerprint for print reuse.
        if added_later(path) && text.is_empty() {
            continue;
        }
        modules.push((name.to_string(), text));
    }
    for (name, text) in replaced {
        if !SYNTAX_MODULES.iter().any(|(module, _, _)| module == name) {
            match modules.iter_mut().find(|(module, _)| module == name) {
                Some(module) => module.1 = text.clone(),
                None => modules.push((name.clone(), text.clone())),
            }
        }
    }
    Ok(modules)
}

pub struct Engine {
    pub grammar: Grammar,
    style: Model,
    display_vocabulary: std::sync::OnceLock<crate::display::vocabulary::Vocabulary>,
    root: u32,
    pub limits: Limits,
    /// Distinct validated meanings; independent of the parser's unbound values.
    pub reading_limit: usize,
}

/// Why a text has no reading.
#[derive(Debug, Clone)]
pub enum Refusal {
    Lexical(String),
    Limit(String),
    NoParse {
        furthest: usize,
        tokens: usize,
        vocabulary_hint: Option<VocabularyHint>,
    },
    Binding(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Lexical(message) | Self::Limit(message) | Self::Binding(message) => {
                f.write_str(message)
            }
            Self::NoParse {
                furthest,
                tokens,
                vocabulary_hint,
            } => {
                write!(f, "stopped at token {furthest} of {tokens}")?;
                if let Some(hint) = vocabulary_hint {
                    write!(f, ". {hint}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Debug)]
pub struct Parsed {
    /// Distinct canonical readings. More than one is reported, never guessed.
    pub readings: Vec<Value>,
    pub counters: Counters,
}

/// Rank an already parsed set using caller-provided context. Higher scores
/// come first, ties keep parser order, and every reading appears in the view.
/// This works with both ability readings and readings with card-level notes.
pub fn rank_readings_by<T, Score: Ord>(
    readings: &[T],
    mut score: impl FnMut(&T) -> Score,
) -> Vec<&T> {
    let mut ranked: Vec<_> = readings.iter().collect();
    ranked.sort_by_cached_key(|reading| std::cmp::Reverse(score(reading)));
    ranked
}

impl Engine {
    /// The style model ranking prints, for tests of the beam itself.
    #[cfg(test)]
    pub(crate) fn style_model(&self) -> &Model {
        &self.style
    }

    pub fn load() -> Result<Self, String> {
        Self::load_with(&[])
    }

    /// The grammar with some modules read from elsewhere, to try rules without a rebuild.
    /// Load with any `--module=name=path` arguments, which replace those modules.
    pub fn load_from_args() -> Result<Self, String> {
        let mut modules = Vec::new();
        for arg in std::env::args().skip(1) {
            if let Some(pair) = arg.strip_prefix("--module=") {
                let (name, path) = pair.split_once('=').ok_or("expected --module=name=path")?;
                let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
                modules.push((name.to_string(), text));
            }
        }
        Self::load_with(&modules)
    }

    /// The grammar in another input directory, read whole as `ORACLE_GRAMMAR_DIR` names one.
    pub fn load_from_dir(root: &std::path::Path) -> Result<Self, String> {
        let mut modules = Vec::new();
        for (name, path, _) in SYNTAX_MODULES {
            let text = read_module_from(root, path)?;
            modules.push(((*name).to_string(), text));
        }
        Self::load_with(&modules)
    }

    pub fn load_with(replaced: &[(String, String)]) -> Result<Self, String> {
        Self::load_grammar(replaced, None)
    }

    /// Load a grammar for a catalog or editor that declares custom vocabulary.
    pub fn load_custom(vocabulary: &crate::vocabulary::CustomVocabulary) -> Result<Self, String> {
        Self::load_grammar(&[], Some(vocabulary))
    }

    fn load_grammar(
        replaced: &[(String, String)],
        vocabulary: Option<&crate::vocabulary::CustomVocabulary>,
    ) -> Result<Self, String> {
        let schema = card::schema()?;
        let modules = syntax(replaced)?;
        let syntax: Vec<(&str, &str)> = modules
            .iter()
            .map(|(n, t)| (n.as_str(), t.as_str()))
            .collect();
        Self::from_grammar(grammar::load_with_vocabulary(
            LEXICAL, &syntax, &schema, vocabulary,
        )?)
    }

    fn from_grammar(mut grammar: Grammar) -> Result<Self, String> {
        let root = *grammar.names.get("card").ok_or("no card rule")?;
        let style = print_style();
        grammar.bind_style(&style);
        Ok(Self {
            grammar,
            style,
            display_vocabulary: std::sync::OnceLock::new(),
            root,
            limits: Limits::default(),
            reading_limit: 256,
        })
    }

    pub fn parse(&self, name: &str, text: &str) -> Result<Parsed, Refusal> {
        self.parse_without(name, text, &RuleSet::default())
    }

    /// How many productions the plain reader took, each checked against `tabnas-ebnf`.
    pub fn plain_reader_agrees() -> Result<usize, String> {
        let modules = syntax(&[])?;
        let syntax: Vec<(&str, &str)> = modules
            .iter()
            .map(|(n, t)| (n.as_str(), t.as_str()))
            .collect();
        grammar::plain_reader_agrees(LEXICAL, &syntax)
    }

    /// Print by these learned weights instead of the built-in table.
    pub fn relearn(&mut self, table: &str) {
        self.style.learn(table);
        self.grammar.bind_style(&self.style);
    }

    pub fn rule_count(&self) -> usize {
        self.grammar.rules.len()
    }

    /// The rules whose names `wanted` accepts.
    pub fn rule_set(&self, wanted: impl Fn(&str) -> bool) -> RuleSet {
        (0u32..)
            .zip(&self.grammar.rules)
            .filter(|(_, rule)| wanted(&rule.name))
            .map(|(id, _)| id)
            .collect()
    }

    /// Parse as if the rules in `off` were not in the grammar.
    pub fn parse_without(&self, name: &str, text: &str, off: &RuleSet) -> Result<Parsed, Refusal> {
        diagnostics::parse(self, name, text, off, false).result
    }

    /// Parse with card type context (for CR 201.5c shortened self-names).
    pub fn parse_types(&self, name: &str, text: &str, types: &[String]) -> Result<Parsed, Refusal> {
        self.parse_without_types(name, text, types, &RuleSet::default())
    }

    /// Parse with card type context (for CR 201.5c shortened self-names) and `off` disabled.
    pub fn parse_without_types(
        &self,
        name: &str,
        text: &str,
        types: &[String],
        off: &RuleSet,
    ) -> Result<Parsed, Refusal> {
        diagnostics::parse_types(self, (name, types), text, off, false).result
    }

    /// Every reading of a text, with the mined rules behind each of its abilities.
    /// Readings of tokens already made, or how far a parse got.
    pub fn read_tokens(&self, name: &str, tokens: &[tokens::Token]) -> Result<Vec<Value>, usize> {
        let mut parser = Parser::new(&self.grammar, tokens, self.limits);
        let values = parser.whole(self.root).unwrap_or_default();
        if values.is_empty() {
            return Err(parser.furthest.min(tokens.len().saturating_sub(1)));
        }
        let mut readings: Vec<Value> = Vec::new();
        for value in values {
            if let Ok(bound) = bind_card(&value, name)
                && !readings.contains(&bound)
            {
                if readings.len() >= self.reading_limit {
                    return Err(parser.furthest.min(tokens.len().saturating_sub(1)));
                }
                readings.push(bound);
            }
        }
        Ok(readings)
    }

    /// Incomplete proposals for the phrase miner, never accepted card readings.
    /// Gap sentinels deliberately have no corresponding complete IR variant.
    pub(crate) fn mining_tokens(
        &self,
        name: &str,
        tokens: &[tokens::Token],
    ) -> Result<Vec<Value>, usize> {
        let mut parser = Parser::new(&self.grammar, tokens, self.limits);
        let values = parser.whole(self.root).unwrap_or_default();
        if values.is_empty() {
            return Err(parser.furthest.min(tokens.len().saturating_sub(1)));
        }
        let mut proposals = Vec::new();
        for value in values {
            if let Ok(bound) =
                bind_surface(&value, name).and_then(|bound| canonical_abilities(&bound))
                && !proposals.contains(&bound)
            {
                proposals.push(bound);
            }
        }
        Ok(proposals)
    }

    /// Why a face prints or does not: the parser's own values for the same abilities,
    /// which the inverse of the grammar should always reach, against what the printer
    /// starts from, ability by ability.
    pub fn print_gap(&self, name: &str, text: &str, abilities: &Value) -> Result<Value, String> {
        let names = Names::of(name);
        let tokens = self.tokenize_oracle(text, &names)?;
        let mut parser = Parser::new(&self.grammar, &tokens, self.limits);
        let wanted = canonical_abilities(abilities)?;
        let raw: Vec<Value> = parser
            .whole(self.root)?
            .iter()
            .map(|value| (**value).clone())
            .filter(|value| bind_card(value, name).is_ok_and(|bound| bound == wanted))
            .collect();
        let prints = |value: &Value| {
            let mut renderer = Renderer::new(&self.grammar, &self.style, 8, Vec::new());
            !renderer.render(self.root, value).is_empty()
        };
        let singly = |value: &Value| -> Vec<Value> {
            value
                .as_array()
                .into_iter()
                .flatten()
                .map(|item| {
                    node!({
                        "kind": item["kind"],
                        "prints": prints(&node!([item])),
                        "value": item,
                    })
                })
                .collect()
        };
        let surfaces = Self::surfaces(abilities, true)?;
        let reaches = |value: &Value| {
            crate::render::Matcher::new(&self.grammar, &tokens).reaches(self.root, value)
        };
        Ok(node!({
            "raw_prints": raw.iter().any(prints),
            "surface_prints": surfaces.iter().any(prints),
            "raw_reaches": raw.iter().any(reaches),
            "surface_reaches": surfaces.iter().any(reaches),
            "raw": raw.first().map(&singly),
            "surface": surfaces.first().map(&singly),
        }))
    }

    /// Mined rules with no nonterminal: sentences, not phrases.
    pub fn literal_rules(&self) -> std::collections::HashSet<String> {
        self.grammar
            .rules
            .iter()
            .filter(|rule| crate::grammar::seeded(&rule.name))
            .filter(|rule| {
                rule.alternatives
                    .iter()
                    .all(|a| !a.syms.iter().any(|sym| matches!(sym, Sym::Rule(_))))
            })
            .map(|rule| rule.name.clone())
            .collect()
    }

    /// Readings with the mined rules behind each ability, as if the rules in `off` were
    /// not in the grammar. Separate sets of tags retain separate entries for the
    /// same bound value, so the audit can reach the reading limit before parsing does.
    pub fn audited(&self, name: &str, text: &str, off: &RuleSet) -> Result<Vec<Audited>, String> {
        self.audited_types(name, &[], text, off)
    }

    pub fn audited_types(
        &self,
        name: &str,
        types: &[String],
        text: &str,
        off: &RuleSet,
    ) -> Result<Vec<Audited>, String> {
        let names = Names::for_card(name, types);
        let Ok(tokens) = self.tokenize_oracle(text, &names) else {
            return Ok(Vec::new());
        };
        let mut parser = Parser::new(&self.grammar, &tokens, self.limits)
            .without(off)
            .with_audit();
        let values = parser.whole(self.root)?;
        let mut out = Vec::new();
        for value in values {
            let mut plain = (*value).clone();
            let mut rules = Vec::new();
            if let Value::Array(items) = &mut plain {
                for item in items {
                    let mut names = Vec::new();
                    crate::parse::take_tags(item, &mut names);
                    rules.push(names);
                }
            }
            if let Ok(bound) = bind_card(&plain, name) {
                let tagged = (bound, rules);
                if !out.contains(&tagged) {
                    out.push(tagged);
                }
            }
        }
        Ok(out)
    }
}

fn bind_card(value: &Value, name: &str) -> Result<Value, String> {
    bind_card_with_source(value, name, false, None)
}

fn bind_card_with_source(
    value: &Value,
    name: &str,
    permanent_source: bool,
    memo: Option<&mut crate::parse::ParseMemo>,
) -> Result<Value, String> {
    diagnostics::bind_cached(value, name, memo, false, permanent_source).map_err(|(_, why)| why)
}

fn permanent_spell_source(types: &[String]) -> bool {
    types.len() <= 64
        && !types
            .iter()
            .any(|kind| matches!(kind.as_str(), "Instant" | "Sorcery" | "Land"))
        && types.iter().any(|kind| {
            matches!(
                kind.as_str(),
                "Artifact" | "Battle" | "Creature" | "Enchantment" | "Planeswalker"
            )
        })
}

fn bind_surface(value: &Value, name: &str) -> Result<Value, String> {
    bind_surface_cached(value, name, None, false)
}

fn binding_context_tag(attachment: bind::Attachment, permanent_source: bool) -> u8 {
    let attachment = match attachment {
        bind::Attachment::None => 0,
        bind::Attachment::Aura => 1,
        bind::Attachment::Equipment => 2,
        bind::Attachment::OtherAura => 3,
    };
    (attachment << 1) | u8::from(permanent_source)
}

fn bind_surface_cached(
    value: &Value,
    name: &str,
    mut memo: Option<&mut crate::parse::ParseMemo>,
    permanent_source: bool,
) -> Result<Value, String> {
    if !permanent_source
        && value
            .as_array()
            .is_some_and(|items| spell_paragraphs::split_ascend(items))
    {
        return Err("ascend belongs to the ordinary spell's resolving instructions".into());
    }
    if !permanent_source
        && value
            .as_array()
            .is_some_and(|items| spell_paragraphs::detached_entry(items))
    {
        return Err("the stated entry modification belongs to the moved target".into());
    }
    // Zero-clone fast path for ordinary multi-ability cards: check per-ability
    // binding cache on borrowed abilities before allocating a cloned card Value.
    if let (Value::Array(items), Some(cache)) = (value, memo.as_deref_mut())
        && !spell_paragraphs::can_merge(items)
        && bind::linked_card_actions::is_plain(value)?
    {
        let attachment = bind::attachment(value);
        let context_tag = binding_context_tag(attachment, permanent_source);
        let mut bound_rcs: Vec<std::rc::Rc<Value>> = Vec::with_capacity(items.len());
        for item in items {
            let digest = crate::heads::value_digest(item);
            if let Some(cached) = cache.get_ability(digest, context_tag, item) {
                match cached {
                    Ok(done) => bound_rcs.push(std::rc::Rc::clone(done)),
                    Err(why) => return Err(why.clone()),
                }
                continue;
            }
            let mut one = item.clone();
            let res =
                bind::bind_held_ability_with_source(&mut one, name, attachment, permanent_source);
            match res {
                Ok(()) => {
                    let rc = std::rc::Rc::new(one);
                    cache.insert_ability(
                        digest,
                        context_tag,
                        item.clone(),
                        Ok(std::rc::Rc::clone(&rc)),
                    );
                    bound_rcs.push(rc);
                }
                Err(why) => {
                    cache.insert_ability(digest, context_tag, item.clone(), Err(why.clone()));
                    return Err(why);
                }
            }
        }
        let mut bound = Value::Array(bound_rcs.into_iter().map(|rc| (*rc).clone()).collect());
        bind::chosen_kinds::check(&bound)?;
        bind::branches::check_gift_frames(&bound)?;
        if let Value::Array(items) = &mut bound {
            for item in items {
                bind::spell_x::lower(item)?;
            }
        }
        return Ok(bound);
    }
    let mut bound = match value {
        Value::Array(items) => Value::Array(spell_paragraphs::merge(items.clone())),
        other => other.clone(),
    };
    let linked_card_sites = bind::linked_card_actions::prepare(&mut bound)?;
    let attachment = bind::attachment(&bound);
    let context_tag = binding_context_tag(attachment, permanent_source);
    if let Value::Array(items) = &mut bound {
        for item in items {
            if let Some(cache) = memo.as_deref_mut() {
                let digest = crate::heads::value_digest(item);
                if let Some(cached) = cache.get_ability(digest, context_tag, item) {
                    match cached {
                        Ok(done) => *item = (**done).clone(),
                        Err(why) => return Err(why.clone()),
                    }
                    continue;
                }
                let raw = item.clone();
                let res =
                    bind::bind_held_ability_with_source(item, name, attachment, permanent_source);
                let stored = res
                    .as_ref()
                    .map(|()| std::rc::Rc::new(item.clone()))
                    .map_err(Clone::clone);
                cache.insert_ability(digest, context_tag, raw, stored);
                res?;
            } else {
                bind::bind_held_ability_with_source(item, name, attachment, permanent_source)?;
            }
        }
    }
    bind::linked_card_actions::lower(&mut bound, &linked_card_sites)?;
    bind::chosen_kinds::check(&bound)?;
    bind::branches::check_gift_frames(&bound)?;
    if let Value::Array(items) = &mut bound {
        for item in items {
            bind::spell_x::lower(item)?;
        }
    }
    Ok(bound)
}

/// Validate a complete ability list in its own casting-cost namespace, without
/// normalizing it or inventing printed card characteristics.
pub fn validate_abilities(value: &impl crate::model::value::Input) -> Result<(), String> {
    let semantic = value.semantic();
    let value = semantic.as_ref();
    let abilities: Vec<Ability> =
        crate::model::value::from_value(value).map_err(|e| format!("typed abilities: {e}"))?;
    if crate::model::value::to_value(&abilities).map_err(|e| e.to_string())? != *value {
        return Err("typed abilities contain unknown or missing fields".into());
    }
    validate::abilities(&abilities)
}

fn print_style() -> Model {
    let mut style = Model::parse(PRINT_MODEL);
    style.learn_defaults(PRINT_WEIGHTS);
    style
}

pub fn canonical_abilities<V: crate::model::value::Input>(value: &V) -> Result<V, String> {
    let mut copy = value.clone();
    canonical::abilities(&mut copy)?;
    Ok(copy)
}

/// Meaning comparison erases presentation explicitly. Canonicalization and
/// print/reparse checks keep it, so metadata loss cannot pass an exact gate.
pub fn semantic_abilities<V: crate::model::value::Input>(value: &V) -> Result<V, String> {
    let mut copy = value.clone();
    canonical::semantic_abilities(&mut copy)?;
    Ok(copy)
}

/// The grammar as one standard EBNF document, semantics left out.
pub fn export() -> String {
    let modules = syntax(&[]).expect("read grammar modules for export");
    let modules: Vec<(&str, &str)> = modules
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let schema = card::schema().expect("read the schema for export");
    let source = grammar::document(LEXICAL, &modules, &schema).expect("write out the tables");
    let mut document = String::new();
    let mut rest = source.as_str();
    while let Some(start) = rest.find("/* @sem") {
        document.push_str(&rest[..start]);
        let body = &rest[start..];
        let Some(end) = body.find("*/") else {
            rest = "";
            break;
        };
        rest = body[end + 2..].trim_start_matches('\n');
    }
    document.push_str(rest);
    document
}

/// Remove only declared presentation labels using the built-in grammar.
/// Engine-bound tools use `Engine::presentation_free` so module overrides apply.
pub fn presentation_free(text: &str) -> String {
    presentation::builtin(text)
}

impl Engine {
    /// The token stream a card's text scans to.
    pub fn tokens_of(&self, name: &str, text: &str) -> Result<Vec<tokens::Token>, String> {
        self.tokens_of_types(name, &[], text)
    }

    /// The token stream a card's text scans to with card type context (CR 201.5c).
    pub fn tokens_of_types(
        &self,
        name: &str,
        types: &[String],
        text: &str,
    ) -> Result<Vec<tokens::Token>, String> {
        self.tokenize_oracle(text, &Names::for_card(name, types))
    }

    fn tokenize_oracle(&self, text: &str, names: &Names) -> Result<Vec<tokens::Token>, String> {
        self.tokenize_oracle_with_meld(text, names, None)
    }

    fn tokenize_oracle_with_meld(
        &self,
        text: &str,
        names: &Names,
        meld: Option<&tokens::MeldNames>,
    ) -> Result<Vec<tokens::Token>, String> {
        tokens::tokenize_with_headings(
            text,
            names,
            &self.grammar.vocabulary,
            &self.grammar.presentation_labels,
            meld,
        )
    }

    /// Whether the grammar derives these tokens, before any binding.
    pub fn recognizes(&self, tokens: &[tokens::Token]) -> Result<bool, String> {
        let mut parser = Parser::new(&self.grammar, tokens, self.limits);
        Ok(!parser
            .recognize(self.root, crate::parse::Search::Verify)?
            .is_empty())
    }
}

/// Where a phrase family matches inside a text the grammar may not parse whole.
pub struct Span {
    pub family: String,
    pub start: usize,
    pub end: usize,
    pub meaning: Value,
}

impl Engine {
    /// The phrases this grammar already knows inside a line, as evidence for a
    /// rule it does not have yet.
    pub fn known_spans(
        &self,
        tokens: &[tokens::Token],
        families: &[&str],
    ) -> Result<Vec<Span>, String> {
        let mut parser = Parser::new(&self.grammar, tokens, self.limits);
        let mut out = Vec::new();
        for family in families {
            let Some(rule) = self.grammar.names.get(*family).copied() else {
                continue;
            };
            for start in 0..tokens.len() {
                for reading in parser.readings_at(rule, start)? {
                    out.push(Span {
                        family: (*family).to_string(),
                        start,
                        end: reading.end,
                        meaning: without_positions(&reading.value),
                    });
                }
            }
        }
        Ok(out)
    }

    /// The first surface form of an ability: its references back to symbols.
    pub fn surface(ability: &Value) -> Result<Value, String> {
        let mut reduced = Value::Array(vec![ability.clone()]);
        canonical::reduced(&mut reduced)?;
        let form = bind::unbind_ability(&reduced[0]);
        form.into_iter()
            .next()
            .ok_or_else(|| "no surface form".to_string())
    }
}

/// A symbol's token position says where it was read, not what it means.
fn without_positions(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                .filter(|(key, _)| !(key.as_str() == "at" && object.contains_key("$sym")))
                .map(|(key, item)| (key.clone(), without_positions(item)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_positions).collect()),
        other => other.clone(),
    }
}

/// One phrase of a card: the family, its words and what they can mean.
pub struct Phrase {
    pub family: String,
    pub words: String,
    pub meaning: Value,
}

impl Engine {
    /// Every reading of these rules in a card, whether or not the whole parse
    /// used it, so a phrase's shapes are the grammar's and not one derivation's.
    pub fn phrases(&self, name: &str, text: &str, families: &[&str]) -> Vec<Phrase> {
        let names = Names::of(name);
        let Ok(tokens) = self.tokenize_oracle(text, &names) else {
            return Vec::new();
        };
        if tokens.len() > self.limits.tokens {
            return Vec::new();
        }
        let mut parser = Parser::new(&self.grammar, &tokens, self.limits);
        // Phrase evidence includes prefixes, even when they cannot finish a card.
        let _ = parser.readings_at(self.root, 0);
        let mut out = Vec::new();
        for family in families {
            let Some(rule) = self.grammar.names.get(*family).copied() else {
                continue;
            };
            for (start, end, value) in parser.spans(rule) {
                out.push(Phrase {
                    family: (*family).to_string(),
                    words: tokens::detokenize(&tokens[start..end], &names),
                    meaning: without_positions(&value),
                });
            }
        }
        out
    }

    /// The tokens around where recognition stopped, for triage.
    pub fn stuck_at(&self, name: &str, text: &str) -> String {
        self.stuck_without(name, text, &RuleSet::default())
    }

    /// Where a parse stops with the rules in `off` out of the grammar.
    pub fn stuck_without(&self, name: &str, text: &str, off: &RuleSet) -> String {
        self.stuck_root(name, text, off, self.root)
    }

    fn stuck_root(&self, name: &str, text: &str, off: &RuleSet, root: u32) -> String {
        let names = Names::of(name);
        let Ok(tokens) = self.tokenize_oracle(text, &names) else {
            return String::new();
        };
        let mut parser = Parser::new(&self.grammar, &tokens, self.limits).without(off);
        let _ = parser.whole(root);
        let at = parser.furthest.min(tokens.len());
        let start = at.saturating_sub(3);
        let end = (at + 2).min(tokens.len());
        let before = tokens::detokenize(&tokens[start..at], &names);
        let after = tokens::detokenize(&tokens[at..end], &names);
        format!("{before} ^ {after}").replace('\n', " / ")
    }
}
