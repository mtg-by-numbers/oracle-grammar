//! Fixed-profile print measurements on immutable native outcomes.
use oracle_ir_grammar::{
    engine::{CardReading, Engine},
    model::value::{Value, from_value, from_value_serde, node},
};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;

const PROFILE: &str = "default-card-keyed-v1";

pub(super) fn write(engine: &Engine, outcomes: &Path, output: impl Write) -> Result<(), String> {
    super::sidecar::process(outcomes, output, |row| quality(engine, row))
}

fn quality(engine: &Engine, row: &Value) -> Result<Value, String> {
    let source = row["source"]
        .get("oracle_text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut out = node!({
        "format_version": 1,
        "profile": PROFILE,
        "identity": row["identity"],
        "name": row["name"],
        "oracle_sha256": hash(source.as_bytes()),
        "semantic_readings": row["semantic_readings"],
        "print_readings": [],
        "print_status": "not_run"
    });
    let stickers = row["record_kind"] == "sticker_sheet";
    if row.get("context").is_none() && !stickers {
        return Ok(out);
    }
    let name = row["name"].as_str().ok_or("missing outcome name")?;
    let context = (!stickers)
        .then(|| from_value_serde(&row["context"]))
        .transpose()
        .map_err(|e| e.to_string())?;
    let readings = row["readings"]
        .as_array()
        .ok_or("missing outcome readings")?;
    let mut measures = Vec::with_capacity(readings.len());
    for (index, reading) in readings.iter().enumerate() {
        let output = if let Some(context) = &context {
            let selected = CardReading {
                abilities: reading["card"]["abilities"].clone(),
                notes: from_value_serde(&reading["notes"]).map_err(|e| e.to_string())?,
            };
            engine.print_card_keyed_with_source(name, &selected, context, &[])
        } else {
            let sheet = from_value(&reading["card"]).map_err(|e| e.to_string())?;
            engine
                .print_sticker_sheet(&sheet)
                .map(|value| value.map(|(_, text)| text))
        };
        let (status, digest, detail) = match output {
            Ok(Some(text)) => {
                let status = if text == source { "exact" } else { "different" };
                (status, Some(hash(text.as_bytes())), None)
            }
            Ok(None) => ("no_verified_spelling", None, None),
            Err(why) => ("error", None, Some(why)),
        };
        measures.push(node!({
            "reading": index, "status": status, "printed_sha256": digest, "detail": detail
        }));
    }
    out["print_status"] = node!(if measures.is_empty() {
        "not_run"
    } else {
        "measured"
    });
    out["print_readings"] = node!(measures);
    Ok(out)
}

fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
