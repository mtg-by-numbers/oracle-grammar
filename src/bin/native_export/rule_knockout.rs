//! Which of the named rules a population can lose together with every reading intact.
//!
//! The faces are the mapped rows of an outcome file, read as the export reads them. With
//! every candidate off, a face that no longer reads the same puts back the fewest of its
//! own candidates it needs, rarest first, until all faces agree on one set. This checks
//! readings only: prints, display templates and fixtures need their own comparison.
use oracle_ir_grammar::{
    corpus,
    engine::{CardInputContext, CardReading, Engine},
    model::value::{Value, from_value_serde, node},
    parse::RuleSet,
};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

/// Each round only puts rules back, so this bounds a search that converges in two or three.
const MAX_ROUNDS: usize = 32;

struct Face {
    name: String,
    text: String,
    context: CardInputContext,
    expected: Vec<CardReading>,
    /// The candidates any derivation of its readings uses.
    uses: Vec<String>,
}

struct Knockout<'a> {
    engine: &'a Engine,
    ids: BTreeMap<String, RuleSet>,
    /// How many faces use each candidate.
    spread: BTreeMap<String, usize>,
}

fn declared(rule: &str) -> &str {
    rule.split_once('#').map_or(rule, |(name, _)| name)
}

impl Knockout<'_> {
    fn reads(&self, face: &Face, off: &BTreeSet<String>) -> bool {
        let off: RuleSet = off
            .iter()
            .flat_map(|rule| &self.ids[rule])
            .copied()
            .collect();
        self.engine
            .parse_card_without_source(&face.name, &face.text, &face.context, &off)
            .is_ok_and(|parsed| {
                parsed.readings.len() == face.expected.len()
                    && face
                        .expected
                        .iter()
                        .all(|want| parsed.readings.contains(want))
            })
    }

    /// The candidates `face` cannot lose while the rest of `off` is gone.
    fn needs(&self, face: &Face, off: &BTreeSet<String>) -> Option<Vec<String>> {
        if self.reads(face, off) {
            return Some(Vec::new());
        }
        let mut kept: Vec<String> = face
            .uses
            .iter()
            .filter(|r| off.contains(*r))
            .cloned()
            .collect();
        kept.sort_by_key(|rule| (self.spread[rule], rule.clone()));
        let mut off: BTreeSet<String> = off.iter().filter(|r| !kept.contains(r)).cloned().collect();
        if !self.reads(face, &off) {
            return None;
        }
        kept.retain(|rule| {
            off.insert(rule.clone());
            let needed = !self.reads(face, &off);
            if needed {
                off.remove(rule);
            }
            needed
        });
        Some(kept)
    }
}

fn face(
    engine: &Engine,
    row: &Value,
    candidates: &BTreeSet<String>,
) -> Result<Option<Face>, String> {
    let readings = row["readings"]
        .as_array()
        .ok_or("missing outcome readings")?;
    if readings.is_empty() || row["record_kind"] == "sticker_sheet" {
        return Ok(None);
    }
    let name = row["name"]
        .as_str()
        .ok_or("missing outcome name")?
        .to_string();
    let text = row["source"]["oracle_text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let context: CardInputContext = from_value_serde(&row["context"]).map_err(|e| e.to_string())?;
    let expected = readings
        .iter()
        .map(|reading| {
            Ok(CardReading {
                abilities: reading["card"]["abilities"].clone(),
                notes: from_value_serde(&reading["notes"]).map_err(|e| e.to_string())?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let uses: BTreeSet<String> = engine
        .face_rule_usage(&name, &text, &context, &expected)
        .map_err(|why| format!("{name}: {why}"))?
        .observed
        .into_iter()
        .filter(|rule| candidates.contains(*rule))
        .map(str::to_string)
        .collect();
    Ok((!uses.is_empty()).then(|| Face {
        name,
        text,
        context,
        expected,
        uses: uses.into_iter().collect(),
    }))
}

pub(super) fn write(
    engine: &Engine,
    outcomes: &Path,
    candidates: &Path,
    mut output: impl Write,
) -> Result<(), String> {
    let names = std::fs::read(candidates).map_err(|e| e.to_string())?;
    let mut off: BTreeSet<String> = serde_json::from_slice(&names).map_err(|e| e.to_string())?;
    let mut ids: BTreeMap<String, RuleSet> = BTreeMap::new();
    for (id, rule) in (0u32..).zip(&engine.grammar.rules) {
        let name = declared(&rule.name);
        if off.contains(name) {
            ids.entry(name.to_string()).or_default().insert(id);
        }
    }
    if let Some(unknown) = off.iter().find(|rule| !ids.contains_key(*rule)) {
        return Err(format!("no rule named {unknown}"));
    }
    let rows = BufReader::new(std::fs::File::open(outcomes).map_err(|e| e.to_string())?)
        .lines()
        .map(|line| {
            let line = line.map_err(|e| e.to_string())?;
            serde_json::from_str::<Value>(&line).map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut faces = Vec::new();
    for item in corpus::parallel(&rows, |row| face(engine, row, &off))? {
        if let Some(face) = item? {
            faces.push(face);
        }
    }
    let mut spread: BTreeMap<String, usize> = off.iter().map(|rule| (rule.clone(), 0)).collect();
    for rule in faces.iter().flat_map(|face| &face.uses) {
        *spread.entry(rule.clone()).or_default() += 1;
    }
    let knockout = Knockout {
        engine,
        ids,
        spread,
    };
    let mut kept: BTreeMap<String, String> = BTreeMap::new();
    for _ in 0..MAX_ROUNDS {
        let needs = corpus::parallel(&faces, |face| knockout.needs(face, &off))?;
        let mut settled = true;
        for (face, needs) in faces.iter().zip(needs) {
            let needs =
                needs.ok_or_else(|| format!("{} needs a rule it does not use", face.name))?;
            for rule in needs {
                if off.remove(&rule) {
                    settled = false;
                    kept.insert(rule, face.name.clone());
                }
            }
        }
        if settled {
            let report = node!({"faces": faces.len(), "removable": off, "kept": kept});
            return serde_json::to_writer(&mut output, &report).map_err(|e| e.to_string());
        }
    }
    Err("the knockout did not settle".into())
}
