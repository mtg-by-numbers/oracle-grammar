//! Tables of names: one spelling a line, with nothing to write by hand.
//!
//! A set brings new card names, flavor words, token names and creature types. Each is one
//! plain line in `grammar/lexicon/`, in any order, spelled as it is printed. The header of a
//! table says what its lines mean, and this module derives the rest: a rule for each line,
//! its terminals, and its place in the list that offers it.
//!
//! ```text
//! # Names of other cards.
//! @list referenced_other_card_name
//! @prefix card_name_
//! @sem String::$text
//! Mind Stone
//! ```
//!
//! `$Text` is the spelling with a capital, for choices that are named so but print in lower
//! case. A table with `@each` has a line only for an irregular member of a model enum. The other
//! members are spelled as the enum names them. Such a line can name its member, offer a second
//! spelling and give plurals: `Member = Spelling | Other -> Plural | Other`.
use crate::grammar::{Notes, fold_after_comma};
use crate::model::ir_schema::{Schema, TypeDef};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeMap;
use tabnas_ebnf::{Element, Kind, Production};

mod subtypes;

/// How a line's first letter is read, since a sentence start folds the words rules use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Initial {
    /// As printed. The default, for names that keep their capital anywhere.
    #[default]
    Printed,
    /// Lowercase: a heading whose words the tokenizer knows and folds.
    Folded,
    /// Either, for a heading whose words are kept out of the vocabulary.
    Either,
}

/// One line: a spelling, then for an enum's table the member it names when that differs,
/// other ways it is spelled, and its plurals when they are irregular.
#[derive(Debug)]
struct Line<'a> {
    at: usize,
    member: Option<&'a str>,
    text: &'a str,
    others: Vec<&'a str>,
    plurals: Vec<&'a str>,
}

#[derive(Debug, Default)]
pub(crate) struct Table<'a> {
    name: &'a str,
    list: &'a str,
    prefix: &'a str,
    sem: &'a str,
    each: Option<&'a str>,
    initial: Initial,
    lines: Vec<Line<'a>>,
}

/// A production with its declaration, as the EBNF loader would have read it.
pub(crate) type Declared = (Production, Notes);

/// Rules derived from tables, and what each adds to a list the syntax modules declare.
#[derive(Default)]
pub(crate) struct Expansion {
    pub(crate) rules: Vec<Declared>,
    pub(crate) lists: BTreeMap<String, Vec<Vec<Element>>>,
    names: FxHashSet<String>,
}

impl Expansion {
    /// Add a rule and return its name. Spellings that differ only in marks, as `Throw` and
    /// `Throw ...`, give the same name, so a later one is numbered.
    fn declare(&mut self, name: String, sem: String, alts: Vec<Vec<Element>>) -> String {
        let free = std::iter::once(name.clone())
            .chain((2..).map(|n| format!("{name}_{n}")))
            .find(|name| !self.names.contains(name))
            .unwrap_or(name);
        self.names.insert(free.clone());
        let production = Production {
            name: free.clone(),
            alts,
            ..Production::default()
        };
        self.rules.push((production, Notes::meaning(sem)));
        free
    }

    fn offer(&mut self, list: &str, alternative: Vec<Element>) {
        let list = self.lists.entry(list.to_string()).or_default();
        list.push(alternative);
    }
}

pub(crate) fn word(literal: &str) -> Element {
    Element {
        kind: Kind::Term {
            literal: literal.to_string(),
            case_sensitive: None,
            token_name: None,
        },
        sp: None,
    }
}

fn reference(name: &str) -> Element {
    Element {
        kind: Kind::Ref {
            name: name.to_string(),
            debt: None,
        },
        sp: None,
    }
}

/// The rule name a spelling gives: `Urza's Mine` is `urzas_mine`.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !matches!(c, '\'' | '\u{2019}') && !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.truncate(out.trim_end_matches('_').len());
    out
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_lowercase);
    first.chain(chars).collect()
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars).collect()
}

/// A string as an `@sem` declaration quotes it.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

impl<'a> Table<'a> {
    /// Read one file. Errors name the file and line, for whoever is adding a set.
    pub(crate) fn parse(name: &'a str, source: &'a str) -> Result<Self, String> {
        let mut table = Table {
            name,
            ..Table::default()
        };
        let mut seen: FxHashMap<&str, usize> = FxHashMap::default();
        for (at, line) in (1..).zip(source.lines()) {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let wrong = |why: String| format!("{name} line {at}: {why}");
            if let Some(directive) = line.strip_prefix('@') {
                let (key, value) = directive.split_once(' ').unwrap_or((directive, ""));
                let value = value.trim();
                match key {
                    "list" => table.list = value,
                    "prefix" => table.prefix = value,
                    "sem" => table.sem = value,
                    "each" => table.each = Some(value),
                    "initial" => {
                        table.initial = match value {
                            "printed" => Initial::Printed,
                            "folded" => Initial::Folded,
                            "either" => Initial::Either,
                            _ => {
                                return Err(wrong(format!(
                                    "no way to read an initial as {value:?}"
                                )));
                            }
                        }
                    }
                    _ => return Err(wrong(format!("unknown directive @{key}"))),
                }
                continue;
            }
            let (spelled, plural) = line.split_once(" -> ").unwrap_or((line, ""));
            let (member, spelled) = match spelled.split_once(" = ") {
                Some((member, spelled)) => (Some(member.trim()), spelled),
                None => (None, spelled),
            };
            let either = |text: &'a str| text.split('|').map(str::trim);
            let mut others: Vec<&str> = either(spelled).collect();
            let text = others.remove(0);
            let plurals: Vec<&str> = either(plural).filter(|text| !text.is_empty()).collect();
            let plain = member.is_none() && others.is_empty() && plurals.is_empty();
            if table.each.is_none() && !plain {
                return Err(wrong("only an @each table takes `=`, `|` or `->`".into()));
            }
            for text in [text].iter().chain(&others).chain(&plurals) {
                if slug(text).is_empty() || text.contains(['"', '\\', '\t']) {
                    return Err(wrong(format!("{text:?} is not a spelling")));
                }
            }
            if let Some(first) = seen.insert(text, at) {
                return Err(wrong(format!("{text:?} is already on line {first}")));
            }
            table.lines.push(Line {
                at,
                member,
                text,
                others,
                plurals,
            });
        }
        if table.list.is_empty() || table.prefix.is_empty() || table.sem.is_empty() {
            return Err(format!("{name}: a table needs @list, @prefix and @sem"));
        }
        // Rule order breaks ties between equal prints, so it must not depend on line order.
        table.lines.sort_by_key(|line| (slug(line.text), line.text));
        Ok(table)
    }

    /// The list this table adds to, and each of its spellings.
    pub(crate) fn spellings(&self) -> (&'a str, impl Iterator<Item = &'a str> + '_) {
        (self.list, self.lines.iter().map(|line| line.text))
    }

    /// The table's irregular members by enum variant. A line for no variant is an error,
    /// because the model must have a name before the grammar can spell it.
    fn members<'t>(
        &'t self,
        variants: &'t [String],
    ) -> Result<FxHashMap<&'t str, &'t Line<'a>>, String> {
        let mut found = FxHashMap::default();
        for line in &self.lines {
            let key = crate::vocabulary::key(line.member.unwrap_or(line.text));
            let variant = variants
                .iter()
                .find(|variant| crate::vocabulary::key(variant) == key)
                .ok_or_else(|| {
                    format!(
                        "{} line {}: the model's {} has no {:?}; add it there first",
                        self.name,
                        line.at,
                        self.each.unwrap_or_default(),
                        line.member.unwrap_or(line.text)
                    )
                })?;
            found.insert(variant.as_str(), line);
        }
        Ok(found)
    }

    fn alternatives(&self, text: &str, vocabulary: &FxHashSet<String>) -> Vec<Vec<Element>> {
        let folded = fold_after_comma(text, |word| vocabulary.contains(word));
        let spellings = match self.initial {
            Initial::Printed => vec![folded],
            Initial::Folded => vec![lower_first(&folded)],
            Initial::Either => {
                let mut both = vec![text.to_string(), lower_first(text)];
                both.dedup();
                both
            }
        };
        spellings.iter().map(|text| vec![word(text)]).collect()
    }

    fn rule(&self, text: &str, sem: String, alts: Vec<Vec<Element>>, out: &mut Expansion) {
        let name = out.declare(format!("{}{}", self.prefix, slug(text)), sem, alts);
        out.offer(self.list, vec![reference(&name)]);
    }
}

/// Whether a grammar module is a table rather than syntax.
pub(crate) fn is_table(module: &str) -> bool {
    module.starts_with("lexicon/")
}

/// Every table among these modules. An empty one belongs to a snapshot without tables.
pub(crate) fn tables<'a>(
    modules: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<Vec<Table<'a>>, String> {
    modules
        .filter(|(name, text)| is_table(name) && !text.is_empty())
        .map(|(name, text)| Table::parse(name, text))
        .collect()
}

/// The names of an enum's plain variants, in order, from the IR or the card vocabulary.
fn variants(schemas: &[&Schema], name: &str) -> Result<Vec<String>, String> {
    let found = schemas.iter().find_map(|schema| schema.types.get(name));
    let Some(TypeDef::Enum { variants, .. }) = found else {
        return Err(format!("the model has no enum {name}"));
    };
    let mut names: Vec<String> = variants
        .iter()
        .filter(|(_, fields)| matches!(fields, crate::model::ir_schema::Fields::Unit))
        .map(|(name, _)| name.clone())
        .collect();
    names.sort();
    Ok(names)
}

/// `CityInABottle` as words: `City In A Bottle`.
fn spaced(variant: &str) -> String {
    let mut out = String::new();
    let mut before = None;
    for c in variant.chars() {
        if c.is_ascii_uppercase() && before.is_some_and(|b: char| b.is_ascii_lowercase()) {
            out.push(' ');
        }
        out.push(c);
        before = Some(c);
    }
    out
}

/// The rules of a table whose entries are a model enum's members.
fn expand_members(
    table: &Table<'_>,
    name: &str,
    schemas: &[&Schema],
    out: &mut Expansion,
) -> Result<(), String> {
    let variants = variants(schemas, name)?;
    let odd = table.members(&variants)?;
    for variant in &variants {
        let line = odd.get(variant.as_str());
        let regular = || {
            let stem = variant.strip_suffix("Counter").unwrap_or(variant);
            spaced(stem).to_lowercase()
        };
        let text = line.map_or_else(regular, |line| line.text.to_string());
        let others = line.iter().flat_map(|line| &line.others);
        let mut alts = vec![vec![word(&text)]];
        alts.extend(others.map(|text| vec![word(text)]));
        table.rule(&text, table.sem.replace("$member", variant), alts, out);
    }
    Ok(())
}

/// Every rule the tables declare. `vocabulary` holds the words of the syntax modules; a
/// capital after a comma folds when its lowercase word is there or in another table.
pub(crate) fn expand(
    tables: &[Table<'_>],
    schemas: &[&Schema],
    mut vocabulary: FxHashSet<String>,
) -> Result<Expansion, String> {
    let mut out = Expansion::default();
    for table in tables {
        match table.each {
            Some("SubType") => subtypes::expand(table, schemas, &mut out)?,
            Some(name) => expand_members(table, name, schemas, &mut out)?,
            None => {}
        }
    }
    let mut known = |text: &str| -> Result<(), String> {
        vocabulary.extend(crate::grammar::words(text)?);
        Ok(())
    };
    for element in out.rules.iter().flat_map(|(p, _)| p.alts.iter().flatten()) {
        if let Kind::Term { literal, .. } = &element.kind {
            known(literal)?;
        }
    }
    let names = || tables.iter().filter(|table| table.each.is_none());
    for table in names() {
        for line in &table.lines {
            match table.initial {
                Initial::Printed => known(line.text)?,
                Initial::Folded => known(&lower_first(line.text))?,
                // The tokenizer does not learn these words either.
                Initial::Either => {}
            }
        }
    }
    for table in names() {
        for line in &table.lines {
            let sem = table.sem.replace("$text", &quoted(line.text));
            let sem = sem.replace("$Text", &quoted(&upper_first(line.text)));
            let alts = table.alternatives(line.text, &vocabulary);
            table.rule(line.text, sem, alts, &mut out);
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "tests/lexicon.rs"]
mod tests;
