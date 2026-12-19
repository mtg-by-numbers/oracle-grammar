//! Record complete source-parse incidence for an explicit outcome population.
use oracle_ir_grammar::{
    engine::{CardReading, Engine},
    model::value::{Value, from_value_serde, node},
};
use std::io::Write;
use std::path::Path;

pub(super) fn write(
    engine: &Engine,
    outcomes: &Path,
    mut output: impl Write,
) -> Result<(), String> {
    let (fingerprint, rules) = engine.phrase_rule_inventory();
    let header = node!({"format_version": 1, "grammar_fingerprint": fingerprint, "rules": rules});
    serde_json::to_writer(&mut output, &header).map_err(|why| why.to_string())?;
    output.write_all(b"\n").map_err(|why| why.to_string())?;
    super::sidecar::process(outcomes, output, |row| usage(engine, row))
}

fn usage(engine: &Engine, row: &Value) -> Result<Value, String> {
    let name = row["name"].as_str().ok_or("missing outcome name")?;
    let mut out = node!({"identity": row["identity"], "name": name, "status": row["status"]});
    let readings = row["readings"]
        .as_array()
        .ok_or("missing outcome readings")?;
    if readings.is_empty() {
        return Ok(out);
    }
    let source = row["source"]["oracle_text"].as_str().unwrap_or_default();
    let result = if row["record_kind"] == "sticker_sheet" {
        let expected: Vec<_> = readings
            .iter()
            .map(|reading| reading["card"].clone())
            .collect();
        engine.sticker_rule_usage(name, source, &expected)
    } else {
        let expected = readings
            .iter()
            .map(|reading| {
                Ok(CardReading {
                    abilities: reading["card"]["abilities"].clone(),
                    notes: from_value_serde(&reading["notes"]).map_err(|why| why.to_string())?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let context = from_value_serde(&row["context"]).map_err(|why| why.to_string())?;
        engine.face_rule_usage(name, source, &context, &expected)
    };
    match result {
        Ok(usage) => {
            out["status"] = node!("mapped");
            out["usage"] = node!(usage);
        }
        Err(why) => {
            out["status"] = node!("unresolved");
            out["detail"] = node!(why.to_string());
        }
    }
    Ok(out)
}
