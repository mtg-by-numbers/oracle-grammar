//! Bounded, scoped additions to the standard grammar vocabulary.
use crate::grammar::{Alternative, Grammar, Rule, RuleId, Sym, fingerprint};
use crate::model::value::{Value, node};
use crate::model::{
    ir_schema::Ty,
    mtg_types::{CustomSubtype, SubType, SubtypeDomain},
};
use crate::pattern::Pattern;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::Read;

const MAX_NAMES: usize = 256;
const MAX_NAME_BYTES: usize = 96;
const MAX_WORDS: usize = 6;

#[derive(Clone, Debug)]
struct SubtypeEntry {
    identity: CustomSubtype,
    plural: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declarations {
    #[serde(default)]
    subtypes: Vec<SubtypeDeclaration>,
    #[serde(default)]
    counters: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubtypeDeclaration {
    domain: SubtypeDomain,
    name: String,
    plural: Option<String>,
}

/// Catalog or editor-local vocabulary. The ordinary engine uses the standard,
/// closed vocabulary. A custom engine gives these declarations both directions.
#[derive(Clone, Debug, Default)]
pub struct CustomVocabulary {
    subtypes: BTreeMap<String, SubtypeEntry>,
    counters: BTreeMap<String, String>,
}

pub(crate) fn key(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn check_name(name: &str) -> Result<(), String> {
    if name.len() > MAX_NAME_BYTES
        || name.split(' ').count() > MAX_WORDS
        || !name.split(' ').all(|word| {
            word.starts_with(char::is_alphabetic)
                && word
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '\''))
        })
    {
        return Err(format!("invalid custom vocabulary spelling: {name:?}"));
    }
    Ok(())
}

impl CustomVocabulary {
    pub fn new() -> Self {
        Self::default()
    }

    /// Read catalog declarations at the file boundary. Entries are validated
    /// through the same methods used by in-process callers.
    pub fn from_json(reader: impl Read) -> Result<Self, String> {
        let max_bytes = (MAX_NAMES * (MAX_NAME_BYTES * 2 + 96)) as u64;
        let mut input = Vec::new();
        reader
            .take(max_bytes + 1)
            .read_to_end(&mut input)
            .map_err(|error| error.to_string())?;
        if input.len() as u64 > max_bytes {
            return Err("custom vocabulary byte limit".into());
        }
        let declarations: Declarations =
            serde_json::from_slice(&input).map_err(|error| error.to_string())?;
        let mut out = Self::new();
        for subtype in declarations.subtypes {
            out.add_subtype(subtype.domain, &subtype.name, subtype.plural.as_deref())?;
        }
        for counter in declarations.counters {
            out.add_counter(&counter)?;
        }
        Ok(out)
    }

    /// Learn one unambiguous new subtype from its printed type line. A type
    /// line with several possible subtype domains uses explicit declarations.
    pub fn infer_type_line(&mut self, line: &str) -> Result<(), String> {
        crate::export::infer_type_line(self, line)
    }

    pub fn add_subtype(
        &mut self,
        domain: SubtypeDomain,
        singular: &str,
        plural: Option<&str>,
    ) -> Result<(), String> {
        check_name(singular)?;
        if let Some(plural) = plural {
            check_name(plural)?;
        }
        let singular_key = key(singular);
        let plural_key = plural.map(key);
        if let Some(previous) = self.subtypes.get(&singular_key)
            && previous.identity.domain == domain
            && previous.identity.name == singular
            && previous.plural.as_deref() == plural
        {
            return Ok(());
        }
        if self.subtypes.values().any(|entry| {
            std::iter::once(entry.identity.name.as_str())
                .chain(entry.plural.as_deref())
                .map(key)
                .any(|used| used == singular_key || plural_key.as_ref() == Some(&used))
        }) {
            return Err(format!("conflicting custom subtype spelling: {singular}"));
        }
        self.check_capacity()?;
        self.subtypes.insert(
            singular_key,
            SubtypeEntry {
                identity: CustomSubtype {
                    domain,
                    name: singular.to_owned(),
                },
                plural: plural.map(str::to_owned),
            },
        );
        Ok(())
    }

    pub fn add_counter(&mut self, name: &str) -> Result<(), String> {
        check_name(name)?;
        let key = key(name);
        if let Some(previous) = self.counters.get(&key) {
            return if previous == name {
                Ok(())
            } else {
                Err(format!("conflicting custom counter spelling: {name}"))
            };
        }
        self.check_capacity()?;
        self.counters.insert(key, name.to_owned());
        Ok(())
    }

    fn check_capacity(&self) -> Result<(), String> {
        if self.subtypes.len() + self.counters.len() >= MAX_NAMES {
            return Err("custom vocabulary name limit".into());
        }
        Ok(())
    }

    pub(crate) fn subtype(&self, key: &str) -> Option<&CustomSubtype> {
        self.subtypes.get(key).map(|entry| &entry.identity)
    }

    pub(crate) fn apply(&self, grammar: &mut Grammar) -> Result<(), String> {
        if self.subtypes.is_empty() && self.counters.is_empty() {
            return Ok(());
        }
        let mut source = String::new();
        for entry in self.subtypes.values() {
            add_subtype(grammar, entry)?;
            source.push_str(&format!("{:?}\n", entry));
        }
        for name in self.counters.values() {
            add_named(
                grammar,
                &["counter_name"],
                name,
                "CounterKind",
                node!({"Named": {"Custom": name}}),
            )?;
            source.push_str(&format!("{name:?}\n"));
        }
        grammar.fingerprint = fingerprint(format!("{}\n{source}", grammar.fingerprint));
        // A release receipt identifies standard, source-only inputs.
        #[cfg(feature = "cli")]
        {
            grammar.input_sha256 = None;
        }
        Ok(())
    }
}

fn add_subtype(grammar: &mut Grammar, entry: &SubtypeEntry) -> Result<(), String> {
    let singular = &entry.identity.name;
    let creature = entry.identity.domain == SubtypeDomain::Creature;
    let value = node!({"kind": "Subtype", "args": SubType::Custom(entry.identity.clone())});
    let hubs: &[_] = if creature {
        &["subtype", "creature_subtype"]
    } else {
        &["subtype"]
    };
    add_named(grammar, hubs, singular, "ObjectFilter", value.clone())?;
    add_word(grammar, "subtype_word", singular)?;
    if creature {
        add_word(grammar, "creature_type_word", singular)?;
    } else {
        add_word(grammar, "other_subtype_word", singular)?;
    }
    if let Some(plural) = &entry.plural {
        add_named(
            grammar,
            &["subtype_plural"],
            plural,
            "ObjectFilter",
            value.clone(),
        )?;
        add_word(
            grammar,
            if creature {
                "creature_type_plural_word"
            } else {
                "other_subtype_plural_word"
            },
            plural,
        )?;
    }
    add_named(
        grammar,
        &["subtype_negated"],
        &format!("non-{singular}"),
        "ObjectFilter",
        node!({"kind": "Not", "args": value}),
    )
}

fn symbols(spelling: &str) -> Vec<Sym> {
    spelling
        .split(' ')
        .map(|word| Sym::Word(word.to_owned()))
        .collect()
}

fn alternative(syms: Vec<Sym>) -> Alternative {
    Alternative {
        holes: vec![None; syms.len()],
        syms,
    }
}

fn hub(grammar: &Grammar, name: &str) -> Result<RuleId, String> {
    grammar
        .names
        .get(name)
        .copied()
        .ok_or_else(|| format!("custom vocabulary requires {name}"))
}

fn add_word(grammar: &mut Grammar, name: &str, spelling: &str) -> Result<(), String> {
    let hub = hub(grammar, name)? as usize;
    let rule = &mut grammar.rules[hub];
    if !matches!(&rule.sem, Some(Pattern::Value(Value::Null))) {
        return Err(format!(
            "custom vocabulary expects a literal word list at {name}"
        ));
    }
    rule.alternatives.push(alternative(symbols(spelling)));
    Ok(())
}

fn add_named(
    grammar: &mut Grammar,
    hubs: &[&str],
    spelling: &str,
    ty: &str,
    value: Value,
) -> Result<(), String> {
    let syms = symbols(spelling);
    let ids = hubs
        .iter()
        .map(|name| hub(grammar, name))
        .collect::<Result<Vec<_>, _>>()?;
    for &id in &ids {
        let rule = &grammar.rules[id as usize];
        if rule.sem.is_some() {
            return Err(format!(
                "custom vocabulary expects an alias list at {}",
                rule.name
            ));
        }
        if rule.alternatives.iter().any(|alt| {
            let [Sym::Rule(child)] = alt.syms.as_slice() else {
                return false;
            };
            grammar.rules[*child as usize]
                .alternatives
                .iter()
                .any(|alt| alt.syms == syms || same_word_spelling(&alt.syms, &syms))
        }) {
            return Err(format!(
                "custom vocabulary shadows the standard spelling {spelling:?}"
            ));
        }
    }
    let id = RuleId::try_from(grammar.rules.len()).map_err(|_| "custom vocabulary rule limit")?;
    let name = format!("custom_vocabulary_{id}");
    if grammar.names.contains_key(&name) {
        return Err(format!("custom vocabulary rule name collision: {name}"));
    }
    grammar.names.insert(name.clone(), id);
    grammar.rules.push(Rule {
        name,
        alternatives: vec![alternative(syms)],
        sem: Some(Pattern::Value(value)),
        ty: Some(Ty::Named(ty.to_owned())),
        prefer: Vec::new(),
    });
    for hub in ids {
        grammar.rules[hub as usize]
            .alternatives
            .push(alternative(vec![Sym::Rule(id)]));
    }
    Ok(())
}

fn same_word_spelling(left: &[Sym], right: &[Sym]) -> bool {
    left.len() == right.len() && left.iter().zip(right).all(|(a, b)| {
        matches!((a, b), (Sym::Word(a), Sym::Word(b)) if a == b || a.eq_ignore_ascii_case(b))
    })
}
