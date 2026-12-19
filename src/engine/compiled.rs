//! Build and load bounded tables of the elaborated bidirectional grammar.
use super::{Engine, LEXICAL, PRINT_MODEL, PRINT_WEIGHTS};
use crate::codec::{self, Decode, Encode, Reader, Writer, grammar::decode_rules};
use crate::grammar::{self, Grammar, Prepared, Rule, RuleId, Sym};
use crate::model::ir::SCHEMA_VERSION;
use crate::pattern::Pattern;
use rustc_hash::FxHashMap as HashMap;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

const MAGIC: &[u8] = b"ORACLE-GRAMMAR-3\n";
const FORMAT: u8 = 1;
const FULL_FORMAT: u8 = 2;
const FULL_BYTES: usize = 40 * 1024 * 1024;
const FULL_RULES: usize = 49152;
const FULL_ALTERNATIVES: usize = 131072;
const LABELS: usize = 4096;
const LABEL_BYTES: usize = 1024;
const BYTES: usize = 8 * 1024 * 1024;
const RULES: usize = 4096;
const ALTERNATIVES: usize = 32768;
const WIDTH: usize = 256;

/// A table holds its rules, then the indexes built from them.
struct Table<'a> {
    format: u8,
    schema: u32,
    lexical: String,
    fingerprint: String,
    full: Option<FullMetadata<'a>>,
}

struct FullMetadata<'a> {
    schema_descriptor: String,
    print_model: String,
    print_weights: String,
    input_sha256: Option<[u8; 32]>,
    presentation_labels: Cow<'a, [String]>,
}

fn schema_descriptor() -> &'static str {
    crate::model::ir_schema::frozen_current_sha256()
}

type Selection = BTreeMap<RuleId, BTreeSet<usize>>;

impl Engine {
    /// Serialize the selected productions, with their already elaborated
    /// meanings. `complete_rules` keeps every alternative of its named rules.
    /// Each remaining multi-alternative dependency must be selected explicitly.
    pub fn compile_slice(
        &self,
        steps: &[String],
        complete_rules: &[&str],
    ) -> Result<Vec<u8>, String> {
        if steps.len() > ALTERNATIVES || complete_rules.len() > RULES {
            return Err("compiled grammar selection exceeds limit".into());
        }
        let mut selected = Selection::new();
        for step in steps {
            if step.starts_with('@') {
                continue;
            }
            let (name, offset) = step.rsplit_once('.').ok_or("invalid production step")?;
            let rule = self.compiled_rule(name)?;
            let offset = offset.parse::<usize>().map_err(|error| error.to_string())?;
            selected.entry(rule).or_default().insert(offset);
        }
        for name in complete_rules {
            let id = self.compiled_rule(name)?;
            selected
                .entry(id)
                .or_default()
                .extend(0..self.grammar.rules[id as usize].alternatives.len());
        }
        self.close_selection(&mut selected)?;
        let index = selected
            .keys()
            .copied()
            .enumerate()
            .map(|(next, old)| {
                Ok((
                    old,
                    RuleId::try_from(next).map_err(|error| error.to_string())?,
                ))
            })
            .collect::<Result<BTreeMap<_, _>, String>>()?;
        let mut rules = Vec::with_capacity(index.len());
        for (id, chosen) in selected {
            let rule = &self.grammar.rules[id as usize];
            let alternatives = chosen
                .into_iter()
                .map(|offset| {
                    let mut alternative = rule.alternatives[offset].clone();
                    for sym in &mut alternative.syms {
                        if let Sym::Rule(old) = sym {
                            *old = index[old];
                        }
                    }
                    alternative
                })
                .collect();
            rules.push(Rule {
                name: rule.name.clone(),
                alternatives,
                sem: rule.sem.clone(),
                ty: rule.ty.clone(),
                prefer: rule.prefer.clone(),
            });
        }
        let mut slice = assemble(rules, FORMAT)?;
        grammar::initialize(&mut slice)?;
        Table {
            format: FORMAT,
            schema: SCHEMA_VERSION,
            lexical: grammar::fingerprint(LEXICAL),
            fingerprint: self.grammar.fingerprint.clone(),
            full: None,
        }
        .encode(&slice)
    }

    /// Serialize the entire loaded grammar, preserving rule IDs, alternative
    /// order, print preferences and presentation metadata. The loaded engine
    /// uses the bundled print style and normal runtime limits by default.
    pub fn compile_full(&self) -> Result<Vec<u8>, String> {
        Table {
            format: FULL_FORMAT,
            schema: SCHEMA_VERSION,
            lexical: grammar::fingerprint(LEXICAL),
            fingerprint: self.grammar.fingerprint.clone(),
            full: Some(FullMetadata {
                schema_descriptor: schema_descriptor().into(),
                print_model: grammar::fingerprint(PRINT_MODEL),
                print_weights: grammar::fingerprint(PRINT_WEIGHTS),
                #[cfg(feature = "cli")]
                input_sha256: self.grammar.input_sha256,
                #[cfg(not(feature = "cli"))]
                input_sha256: None,
                presentation_labels: Cow::Borrowed(&self.grammar.presentation_labels),
            }),
        }
        .encode(&self.grammar)
    }

    fn compiled_rule(&self, name: &str) -> Result<RuleId, String> {
        self.grammar
            .names
            .get(name)
            .copied()
            .ok_or_else(|| format!("unknown rule {name}"))
    }

    fn close_selection(&self, selected: &mut Selection) -> Result<(), String> {
        let mut pending: Vec<_> = selected.keys().copied().collect();
        let mut alternatives = 0;
        while let Some(id) = pending.pop() {
            let rule = &self.grammar.rules[id as usize];
            let offsets = &selected[&id];
            alternatives += offsets.len();
            if selected.len() > RULES || alternatives > ALTERNATIVES {
                return Err("compiled grammar exceeds rule or alternative limit".into());
            }
            let mut children = Vec::new();
            for offset in offsets {
                let alternative = rule
                    .alternatives
                    .get(*offset)
                    .ok_or_else(|| format!("unknown alternative {}.{offset}", rule.name))?;
                for sym in &alternative.syms {
                    let Sym::Rule(child) = sym else { continue };
                    if !selected.contains_key(child) {
                        children.push(*child);
                    }
                }
            }
            for child in children {
                if selected.contains_key(&child) {
                    continue;
                }
                let dependency = &self.grammar.rules[child as usize];
                let alternatives = match dependency.alternatives.len() {
                    0 => BTreeSet::new(),
                    1 => BTreeSet::from([0]),
                    _ => return Err(format!("select alternatives of {}", dependency.name)),
                };
                selected.insert(child, alternatives);
                pending.push(child);
            }
        }
        if !selected.contains_key(&self.root) {
            return Err("select the card rule".into());
        }
        Ok(())
    }

    /// Read a compiler-produced table, bounding its decoded size.
    pub fn from_compiled_reader(reader: impl Read) -> Result<Self, String> {
        let mut bytes = Vec::new();
        reader
            .take(FULL_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        Self::from_compiled(&bytes)
    }

    /// Load a compiler-produced table without reading EBNF. The Wasm build
    /// uses frozen schema descriptors. Native validation checks constructed IR.
    pub fn from_compiled(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > FULL_BYTES {
            return Err("compiled grammar exceeds byte limit".into());
        }
        let payload = bytes
            .strip_prefix(MAGIC)
            .ok_or("not a compiled grammar table of this version")?;
        let mut input = Reader::new(payload)?;
        let (table, rules, prepared) = Table::decode(&mut input)?;
        input.finish()?;
        let limit = if table.format == FULL_FORMAT {
            FULL_BYTES
        } else {
            BYTES
        };
        if bytes.len() > limit {
            return Err("compiled grammar exceeds byte limit".into());
        }
        if table.schema != SCHEMA_VERSION || table.lexical != grammar::fingerprint(LEXICAL) {
            return Err("compiled grammar version, schema or lexical mismatch".into());
        }
        table.validate(&rules)?;
        let mut grammar = assemble(rules, table.format)?;
        if let Some(metadata) = table.full {
            if metadata.schema_descriptor != schema_descriptor()
                || metadata.print_model != grammar::fingerprint(PRINT_MODEL)
                || metadata.print_weights != grammar::fingerprint(PRINT_WEIGHTS)
            {
                return Err("compiled grammar schema descriptor or print style mismatch".into());
            }
            grammar.fingerprint = table.fingerprint;
            grammar.presentation_labels = metadata.presentation_labels.into_owned();
            #[cfg(feature = "cli")]
            {
                grammar.input_sha256 = metadata.input_sha256;
            }
        } else {
            grammar.fingerprint = format!("compiled-{}", grammar::fingerprint(bytes));
        }
        grammar::initialize_with(&mut grammar, Some(prepared))?;
        crate::model::canonical::schema()?;
        Self::from_grammar(grammar)
    }
}

/// A grammar of these rules, before it is indexed.
fn assemble(rules: Vec<Rule>, format: u8) -> Result<Grammar, String> {
    let mut grammar = Grammar {
        rules,
        ..Grammar::default()
    };
    for (id, rule) in grammar.rules.iter().enumerate() {
        let id = RuleId::try_from(id).map_err(|error| error.to_string())?;
        if let Some(previous) = grammar.names.insert(rule.name.clone(), id) {
            // Source loading reserves empty slots for earlier declarations
            // of a name. Keep the slots and the final lookup unchanged.
            let shadowed = &grammar.rules[previous as usize];
            if format != FULL_FORMAT
                || !shadowed.alternatives.is_empty()
                || shadowed.sem.is_some()
                || shadowed.ty.is_some()
                || !shadowed.prefer.is_empty()
            {
                return Err(format!("duplicate compiled rule {}", rule.name));
            }
        }
    }
    Ok(grammar)
}

fn inverses(input: &mut Reader<'_>, rules: &[Rule]) -> codec::Result<HashMap<RuleId, Pattern>> {
    let inverses = HashMap::<RuleId, Pattern>::decode(input)?;
    if inverses.keys().any(|rule| *rule as usize >= rules.len()) {
        return Err("compiled grammar has an inverse for an unknown rule".into());
    }
    Ok(inverses)
}

impl Table<'_> {
    fn encode(&self, grammar: &Grammar) -> Result<Vec<u8>, String> {
        self.validate(&grammar.rules)?;
        let mut out = Writer::default();
        out.u8(self.format);
        out.u32(self.schema);
        out.str(&self.lexical);
        out.str(&self.fingerprint);
        if let Some(metadata) = &self.full {
            out.str(&metadata.schema_descriptor);
            out.str(&metadata.print_model);
            out.str(&metadata.print_weights);
            metadata
                .input_sha256
                .map(|digest| digest.to_vec())
                .encode(&mut out);
            metadata.presentation_labels.encode(&mut out);
        }
        codec::grammar::encode_rules(&grammar.rules, &mut out);
        grammar.literal_inverses.encode(&mut out);
        grammar.conjunction_inverses.encode(&mut out);
        grammar.list_shapes.encode(&mut out);
        let limit = if self.format == FULL_FORMAT {
            FULL_BYTES
        } else {
            BYTES
        };
        out.finish(MAGIC, limit)
    }

    fn decode(input: &mut Reader<'_>) -> codec::Result<(Self, Vec<Rule>, Prepared)> {
        let format = input.u8()?;
        if format != FORMAT && format != FULL_FORMAT {
            return Err("compiled grammar version, schema or lexical mismatch".into());
        }
        let schema = input.u32()?;
        let lexical = String::decode(input)?;
        let fingerprint = String::decode(input)?;
        let full = if format == FULL_FORMAT {
            let schema_descriptor = String::decode(input)?;
            let print_model = String::decode(input)?;
            let print_weights = String::decode(input)?;
            let input_sha256 = Option::<Vec<u8>>::decode(input)?
                .map(|digest| <[u8; 32]>::try_from(digest.as_slice()))
                .transpose()
                .map_err(|_| "compiled grammar has an invalid source digest")?;
            Some(FullMetadata {
                schema_descriptor,
                print_model,
                print_weights,
                input_sha256,
                presentation_labels: Cow::Owned(Vec::decode(input)?),
            })
        } else {
            None
        };
        let rules = decode_rules(input)?;
        let prepared = Prepared {
            literal_inverses: inverses(input, &rules)?,
            conjunction_inverses: inverses(input, &rules)?,
            list_shapes: crate::list_shapes::ListShapes::decode(input, &rules)?,
        };
        let table = Self {
            format,
            schema,
            lexical,
            fingerprint,
            full,
        };
        Ok((table, rules, prepared))
    }

    fn validate(&self, rules: &[Rule]) -> Result<(), String> {
        let (rule_limit, alternative_limit) = if self.format == FULL_FORMAT {
            (FULL_RULES, FULL_ALTERNATIVES)
        } else {
            (RULES, ALTERNATIVES)
        };
        if rules.len() > rule_limit
            || rules
                .iter()
                .map(|rule| rule.alternatives.len())
                .sum::<usize>()
                > alternative_limit
        {
            return Err("compiled grammar exceeds rule or alternative limit".into());
        }
        if self.full.as_ref().is_some_and(|metadata| {
            metadata.presentation_labels.len() > LABELS
                || metadata
                    .presentation_labels
                    .iter()
                    .any(|label| label.len() > LABEL_BYTES)
        }) {
            return Err("compiled grammar exceeds presentation label limit".into());
        }
        for rule in rules {
            for alternative in &rule.alternatives {
                if alternative.syms.len() > WIDTH
                    || alternative.syms.len() != alternative.holes.len()
                {
                    return Err(format!("invalid compiled alternative in {}", rule.name));
                }
                if alternative
                    .syms
                    .iter()
                    .any(|sym| matches!(sym, Sym::Rule(id) if *id as usize >= rules.len()))
                {
                    return Err(format!("invalid compiled rule reference in {}", rule.name));
                }
            }
        }
        Ok(())
    }
}
