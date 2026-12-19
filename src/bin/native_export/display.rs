//! Attribute exact source bytes to every reading in a pilot or pack export.
use oracle_ir_grammar::{
    display::DisplayError,
    engine::{CardReading, Engine},
    model::value::{Value, from_value_serde, node},
};
use std::{io::Write, path::Path};

pub(super) fn write(engine: &Engine, outcomes: &Path, output: impl Write) -> Result<(), String> {
    super::sidecar::process(outcomes, output, |row| attributed(engine, row))
}

fn attributed(engine: &Engine, row: &Value) -> Result<Value, String> {
    let mut out = node!({
        "format_version": 1, "identity": row["identity"], "name": row["name"],
        "semantic_readings": row["semantic_readings"], "status": "not_run",
        "results": [],
    });
    if row.get("context").is_none() {
        return Ok(out);
    }
    let name = row["name"].as_str().ok_or("missing outcome name")?;
    let context = from_value_serde(&row["context"]).map_err(|e| e.to_string())?;
    let text = row["source"]["oracle_text"].as_str().unwrap_or_default();
    let readings = row["readings"]
        .as_array()
        .ok_or("missing outcome readings")?;
    let mut records = Vec::with_capacity(readings.len());
    for (index, reading) in readings.iter().enumerate() {
        let selected = CardReading {
            abilities: reading["card"]["abilities"].clone(),
            notes: from_value_serde(&reading["notes"]).map_err(|e| e.to_string())?,
        };
        records.push(
            match engine.display_source(name, text, &context, &selected) {
                Ok(template) => {
                    node!({"reading":index, "status":"attributed", "template":template})
                }
                Err(why) => {
                    let status = match &why {
                        DisplayError::LimitExceeded(_) => "limit",
                        DisplayError::ConflictingAttribution(_) => "conflict",
                        DisplayError::UnsupportedAttribution(_) => "unsupported",
                        _ => "verification_failed",
                    };
                    node!({"reading":index, "status":status, "message":why.to_string()})
                }
            },
        );
    }
    out["status"] = node!("measured");
    out["results"] = node!(records);
    Ok(out)
}
