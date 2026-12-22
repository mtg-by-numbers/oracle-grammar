//! Native face distribution: every input occurrence has an explicit outcome.
//! Source characteristics are read independently of reference IR. Printing is
//! deliberately a separate gate; these exports claim parsing and validation.
use crate::engine::{CardNote, CardReading, Engine, LayoutReminder, Refusal};
use crate::model::mtg_types::CardType;
use crate::model::value::{Input, Value, node};
use crate::model::{canonical, ir, validate};
use crate::tokens::MeldNames;

mod source;
#[cfg(test)]
#[path = "tests/native_export.rs"]
mod tests;

/// One source occurrence, identified by provider record and face position.
pub struct SourceFace {
    pub identity: Value,
    pub name: String,
    pub text: String,
    pub source: Value,
    /// The other face's printed card types, for verifying an Adventure note.
    pub adventure_partner_types: Vec<CardType>,
    pub transform_front: Option<String>,
    pub context: Result<(ir::Characteristics, crate::engine::PrintedPowerToughness), String>,
}

/// Decode original Scryfall Oracle bulk JSON, without rewriting Oracle text.
/// Unsupported source characteristics become per-face refusals, never defaults.
pub fn scryfall(records: &[impl Input]) -> Result<Vec<SourceFace>, String> {
    source::scryfall(records, None)
}

/// Decode source metadata with the same vocabulary used to load a custom engine.
pub fn scryfall_with_vocabulary(
    records: &[impl Input],
    vocabulary: &crate::vocabulary::CustomVocabulary,
) -> Result<Vec<SourceFace>, String> {
    source::scryfall(records, Some(vocabulary))
}

pub(crate) use source::infer_type_line;

fn refusal(why: Refusal) -> (&'static str, String) {
    match why {
        Refusal::Limit(why) => ("limit", why),
        Refusal::Lexical(why) => ("lexical", why),
        Refusal::Binding(why) => ("binding", why),
        Refusal::NoParse { .. } => ("no_parse", why.to_string()),
    }
}

fn cards(
    name: &str,
    characteristics: &ir::Characteristics,
    readings: Vec<CardReading>,
) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    for reading in readings {
        let abilities =
            crate::model::value::from_value(reading.abilities).map_err(|e| e.to_string())?;
        let card = ir::Card {
            schema_version: ir::SCHEMA_VERSION,
            name: name.to_owned(),
            characteristics: characteristics.clone(),
            abilities,
        };
        validate::card(&card)?;
        let card = canonical::card(&card)?;
        validate::card(&card)?;
        let value = node!({"card":card,"notes":reading.notes});
        if !out.contains(&value) {
            out.push(value);
        }
    }
    out.sort_by_cached_key(Value::to_string);
    Ok(out)
}

fn set_readings(row: &mut Value, readings: Vec<Value>) -> Result<(), (&'static str, String)> {
    if readings.is_empty() {
        return Err(("validation", "empty native reading set".into()));
    }
    let mut distinct_cards: Vec<&Value> = Vec::new();
    for reading in &readings {
        if !distinct_cards.contains(&&reading["card"]) {
            distinct_cards.push(&reading["card"]);
        }
    }
    row["status"] = node!(if distinct_cards.len() == 1 {
        "unique"
    } else {
        "ambiguous"
    });
    row["semantic_readings"] = node!(distinct_cards.len());
    row["readings"] = node!(readings);
    Ok(())
}

fn sticker_readings(engine: &Engine, face: &SourceFace) -> Result<Vec<Value>, Refusal> {
    let sheets = engine.parse_sticker_sheet(&face.name, &face.text)?;
    let mut readings = Vec::with_capacity(sheets.len());
    for card in sheets {
        readings.push(node!({"card":card, "notes":[]}));
    }
    readings.sort_by_cached_key(Value::to_string);
    readings.dedup();
    Ok(readings)
}

fn meld_names(face: &SourceFace) -> Option<MeldNames> {
    if face.identity["layout"] != "meld" {
        return None;
    }
    let parts = face.source["all_parts"].as_array()?;
    if parts.len() > 64 {
        return None;
    }
    let mut names = parts
        .iter()
        .filter(|part| part["component"] == "meld_part")
        .map(|part| part["name"].as_str());
    let first = names.next()??;
    let second = names.next()??;
    if names.next().is_some() || first == second {
        return None;
    }
    let partner = match face.name.as_str() {
        name if name == first => second,
        name if name == second => first,
        _ => return None,
    };
    let mut results = parts
        .iter()
        .filter(|part| part["component"] == "meld_result")
        .map(|part| part["name"].as_str());
    let result = results.next()??;
    let names = MeldNames {
        partner: partner.to_owned(),
        result: result.to_owned(),
    };
    (results.next().is_none() && names.valid_for(&face.name)).then_some(names)
}

/// Exhaustive native results, including all distinct supported interpretations.
/// Any resource-limit result discards partial success for this occurrence.
pub fn outcome(engine: &Engine, face: &SourceFace) -> Value {
    let mut row = node!({
        "format_version":1, "schema_version":ir::SCHEMA_VERSION,
        "identity":face.identity, "name":face.name, "source":face.source,
        "status":"refused", "readings":[]
    });
    let result = (|| {
        if face.source["type_line"] == "Stickers" {
            row["format_version"] = node!(2);
            row["record_kind"] = node!("sticker_sheet");
            return set_readings(&mut row, sticker_readings(engine, face).map_err(refusal)?);
        }
        let (characteristics, printed) = face
            .context
            .as_ref()
            .map_err(|why| ("unsupported_source", why.clone()))?;
        let mut context = engine
            .card_input_context(&face.name, &face.text, characteristics, printed.clone())
            .map_err(|why| ("source_context", why))?;
        context.transform_front = face.transform_front.clone();
        context.meld = meld_names(face);
        // A Station box describes its conditional animation stage. It is not
        // an unconditional base P/T characteristic of the source artifact.
        if context.station_present {
            context.characteristics.power_toughness = None;
        }
        let parsed = engine
            .parse_card_with_source(&face.name, &face.text, &context)
            .map_err(refusal)?;
        for reading in &parsed.readings {
            for note in &reading.notes {
                let matches = match note {
                    CardNote::LayoutReminder(LayoutReminder::Adventure(kind)) => {
                        face.identity["layout"] == "adventure"
                            && face
                                .adventure_partner_types
                                .iter()
                                .any(|ty| kind.matches(ty))
                    }
                    CardNote::LayoutReminder(LayoutReminder::Room) => {
                        face.identity["layout"] == "split"
                    }
                    CardNote::LayoutReminder(LayoutReminder::Omen) => {
                        matches!(face.identity["layout"].as_str(), Some("adventure" | "omen"))
                    }
                    CardNote::LayoutReminder(LayoutReminder::Vengeance) => {
                        face.identity["layout"] == "adventure" && face.identity["face_index"] == 1
                    }
                    CardNote::LayoutReminder(LayoutReminder::Siege) => {
                        face.identity["layout"] == "transform" && face.identity["face_index"] == 0
                    }
                    CardNote::LayoutReminder(LayoutReminder::OngoingScheme) => {
                        face.identity["layout"] == "scheme"
                    }
                    CardNote::MeldWith(partner) => context
                        .meld
                        .as_ref()
                        .is_some_and(|names| &names.partner == partner),
                    _ => true,
                };
                if !matches {
                    return Err((
                        "source_context",
                        "layout reminder disagrees with the source record".into(),
                    ));
                }
            }
        }
        let readings = cards(&face.name, &context.characteristics, parsed.readings)
            .map_err(|why| ("validation", why))?;
        set_readings(&mut row, readings)?;
        row["context"] = node!(context);
        row["work"] = node!(parsed.counters);
        Ok(())
    })();
    if let Err((stage, message)) = result {
        row["status"] = node!(if stage == "limit" { "limit" } else { "refused" });
        row["stage"] = node!(stage);
        row["message"] = node!(message);
    }
    row
}
