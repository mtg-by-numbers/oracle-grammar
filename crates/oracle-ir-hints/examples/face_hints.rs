//! Derive the hints for every face of a native face export, and check them.
//!
//! Reads `faces.jsonl` records on standard input (decompress the release
//! asset first) and writes one tab-separated row per face, or per class:
//!
//! ```text
//! gzip -dc faces.jsonl.gz | face_hints faces   > face-hints.tsv
//! gzip -dc faces.jsonl.gz | face_hints classes > classes.tsv
//! ```
//!
//! An optional second argument names a file of provider ids, one a line, and
//! restricts the run to those records. Totals go to standard error. The run
//! fails if a face cannot be read as the compiled schema, if a hint is not
//! derived, or if a class changes when the contract erases presentation.
//! It parses no card text and needs no grammar.
use oracle_ir::ir::{Ability, Card};
use oracle_ir_contract::value::{Value, from_value};
use oracle_ir_contract::{json_input, presentation};
use oracle_ir_hints::{AbilityClass, Bound, Extents, face_classes, face_extents};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};

#[derive(Default)]
struct Totals {
    records: u64,
    faces: u64,
    abilities: u64,
    /// Records that are not ordinary faces, such as sticker sheets.
    other_records: u64,
    failures: Vec<String>,
    /// Count and first provider id of each class.
    classes: BTreeMap<AbilityClass, (u64, String)>,
}

struct Face {
    provider_id: String,
    face_index: u64,
    classes: Vec<AbilityClass>,
    extents: Extents,
}

fn bound(bound: Bound) -> String {
    match bound {
        Bound::AtMost(number) => number.to_string(),
        Bound::Varies { on_x: true } => "X".into(),
        Bound::Varies { on_x: false } => "varies".into(),
        Bound::Unbounded => "unbounded".into(),
    }
}

fn extents_row(extents: &Extents) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        extents.abilities,
        extents.ability_nodes,
        extents.instructions,
        extents.effects,
        bound(extents.target_slots),
        bound(extents.targets),
        extents.mode_options,
        bound(extents.modes_chosen),
        extents.tree_depth,
        extents.depends_on_x,
    )
}

const EXTENT_COLUMNS: &str = "abilities\tability_nodes\tinstructions\teffects\ttarget_slots\t\
     targets\tmode_options\tmodes_chosen\ttree_depth\tdepends_on_x";

/// The hints of one record, or `None` when it is not an ordinary face.
fn derive(record: &Value) -> Result<Option<Face>, String> {
    if !record["record_kind"].is_null() {
        return Ok(None);
    }
    let provider_id = record["identity"]["provider_id"]
        .as_str()
        .ok_or("record has no provider id")?
        .to_string();
    let face_index = record["identity"]["face_index"].as_u64().unwrap_or(0);
    let tree = &record["readings"][0]["card"];
    let card: Card = from_value(tree).map_err(|error| error.to_string())?;
    let classes = face_classes(&card).map_err(|error| error.to_string())?;
    let extents = face_extents(&card).map_err(|error| error.to_string())?;

    // The contract's own eraser is an independent statement of what
    // presentation is. A class must not see what it removes.
    let mut erased = tree["abilities"].clone();
    presentation::erase_abilities(&mut erased)?;
    let erased: Vec<Ability> = from_value(&erased).map_err(|error| error.to_string())?;
    for (ability, class) in erased.iter().zip(&classes) {
        let plain = oracle_ir_hints::ability_class(ability).map_err(|error| error.to_string())?;
        if plain != *class {
            return Err("class changed when presentation was erased".into());
        }
    }
    Ok(Some(Face {
        provider_id,
        face_index,
        classes,
        extents,
    }))
}

fn wanted_ids(path: Option<&String>) -> Result<Option<BTreeSet<String>>, String> {
    let Some(path) = path else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    Ok(Some(
        text.lines()
            .filter_map(|line| line.split_whitespace().next())
            .map(str::to_string)
            .collect(),
    ))
}

fn summary(totals: &Totals, pool: &Extents) {
    let mut counts: Vec<u64> = totals.classes.values().map(|(count, _)| *count).collect();
    counts.sort_unstable_by(|a, b| b.cmp(a));
    eprintln!(
        "records {}  faces {}  other records {}  abilities {}  classes {}  used once {}",
        totals.records,
        totals.faces,
        totals.other_records,
        totals.abilities,
        counts.len(),
        counts.iter().filter(|count| **count == 1).count(),
    );
    for top in [10usize, 100, 500, 1000, 5000] {
        let covered: u64 = counts.iter().take(top).sum();
        eprintln!("top {top} classes cover {covered} abilities");
    }
    eprintln!("pool extents\n{EXTENT_COLUMNS}\n{}", extents_row(pool));
    for failure in totals.failures.iter().take(20) {
        eprintln!("FAILED {failure}");
    }
    eprintln!("failures {}", totals.failures.len());
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let by_class = match args.first().map(String::as_str) {
        Some("faces") => false,
        Some("classes") => true,
        _ => {
            return Err("usage: face_hints faces|classes [PROVIDER-IDS-FILE] < faces.jsonl".into());
        }
    };
    let wanted = wanted_ids(args.get(1))?;
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut totals = Totals::default();
    let mut pool = Extents::EMPTY;
    if !by_class {
        writeln!(out, "provider_id\tface_index\t{EXTENT_COLUMNS}\tclasses").map_err(io)?;
    }
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(io)?;
        if line.trim().is_empty() {
            continue;
        }
        let record = json_input::value(&line)?;
        if let Some(wanted) = &wanted
            && !record["identity"]["provider_id"]
                .as_str()
                .is_some_and(|id| wanted.contains(id))
        {
            continue;
        }
        totals.records += 1;
        let face = match derive(&record) {
            Ok(Some(face)) => face,
            Ok(None) => {
                totals.other_records += 1;
                continue;
            }
            Err(problem) => {
                let id = record["identity"]["provider_id"].as_str().unwrap_or("?");
                totals.failures.push(format!("{id}: {problem}"));
                continue;
            }
        };
        totals.faces += 1;
        totals.abilities += face.classes.len() as u64;
        pool.cover(&face.extents);
        if !by_class {
            let ids: Vec<String> = face.classes.iter().map(|c| c.id().to_string()).collect();
            writeln!(
                out,
                "{}\t{}\t{}\t{}",
                face.provider_id,
                face.face_index,
                extents_row(&face.extents),
                ids.join(",")
            )
            .map_err(io)?;
        }
        for class in face.classes {
            let entry = totals
                .classes
                .entry(class)
                .or_insert_with(|| (0, face.provider_id.clone()));
            entry.0 += 1;
        }
    }
    if by_class {
        let mut rows: Vec<_> = totals.classes.iter().collect();
        rows.sort_by(|a, b| b.1.0.cmp(&a.1.0).then_with(|| a.0.cmp(b.0)));
        writeln!(out, "abilities\tclass\tfirst_provider_id\tskeleton").map_err(io)?;
        for (class, (count, first)) in rows {
            writeln!(
                out,
                "{count}\t{}\t{first}\t{}",
                class.id(),
                class.skeleton()
            )
            .map_err(io)?;
        }
    }
    out.flush().map_err(io)?;
    summary(&totals, &pool);
    if totals.failures.is_empty() {
        Ok(())
    } else {
        Err(format!("{} faces failed", totals.failures.len()))
    }
}

fn io(error: std::io::Error) -> String {
    error.to_string()
}
