//! Immutable input descriptors, independent of whichever IR compiles today.
use crate::ir_schema::Schema;
use std::sync::OnceLock;

const FIRST_FROZEN_EPOCH: u32 = 194;
const FROZEN_EPOCH_COUNT: usize = (crate::ir::SCHEMA_VERSION - FIRST_FROZEN_EPOCH) as usize;

fn frozen_input(version: u32) -> &'static Schema {
    static INPUTS: [OnceLock<Schema>; FROZEN_EPOCH_COUNT] =
        [const { OnceLock::new() }; FROZEN_EPOCH_COUNT];
    INPUTS[(version - FIRST_FROZEN_EPOCH) as usize].get_or_init(|| {
        let text = crate::ir_schema::frozen_json(version).expect("frozen descriptor exists");
        decode_frozen(text, version).expect("typed frozen schema descriptor")
    })
}

pub(crate) fn decode_frozen(source: &str, version: u32) -> Result<Schema, String> {
    #[derive(serde::Deserialize)]
    struct Descriptor {
        schema_version: u32,
        schema: Schema,
    }
    let descriptor: Descriptor = serde_json::from_str(source).map_err(|error| error.to_string())?;
    if descriptor.schema_version != version {
        return Err("frozen schema version mismatch".into());
    }
    Ok(descriptor.schema)
}

pub(super) fn legacy_authoring() -> &'static Schema {
    static AUTHORING: OnceLock<Schema> = OnceLock::new();
    AUTHORING.get_or_init(|| {
        decode_frozen(crate::ir_schema::frozen_authoring_json(), 185)
            .expect("frozen schema-185 descriptors")
    })
}

pub(super) fn input(version: u32) -> Result<&'static Schema, String> {
    static NAMED_TURNS: OnceLock<Schema> = OnceLock::new();
    static LINKED_HISTORY: OnceLock<Schema> = OnceLock::new();
    static RECEIPTS_192: OnceLock<Schema> = OnceLock::new();
    static MANA_REPLACEMENTS_193: OnceLock<Schema> = OnceLock::new();
    match version {
        190 => Ok(NAMED_TURNS.get_or_init(|| {
            let value: crate::value::Value = serde_json::from_str(
                crate::ir_schema::frozen_json(190).expect("frozen descriptor exists"),
            )
            .expect("frozen schema-190 descriptors");
            assert_eq!(value["schema_version"], 190);
            crate::value::from_value_serde(&value["schema"]).expect("typed schema-190 descriptors")
        })),
        191 => Ok(LINKED_HISTORY.get_or_init(|| {
            let value: crate::value::Value = serde_json::from_str(
                crate::ir_schema::frozen_json(191).expect("frozen descriptor exists"),
            )
            .expect("frozen schema-191 descriptors");
            assert_eq!(value["schema_version"], 191);
            crate::value::from_value_serde(&value["schema"]).expect("typed schema-191 descriptors")
        })),
        192 => Ok(RECEIPTS_192.get_or_init(|| {
            let value: crate::value::Value = serde_json::from_str(
                crate::ir_schema::frozen_json(192).expect("frozen descriptor exists"),
            )
            .expect("frozen schema-192 descriptors");
            crate::value::from_value_serde(&value["schema"]).expect("typed schema-192 descriptors")
        })),
        193 => Ok(MANA_REPLACEMENTS_193.get_or_init(|| {
            let value: crate::value::Value = serde_json::from_str(
                crate::ir_schema::frozen_json(193).expect("frozen descriptor exists"),
            )
            .expect("frozen schema-193 descriptors");
            crate::value::from_value_serde(&value["schema"]).expect("typed schema-193 descriptors")
        })),
        FIRST_FROZEN_EPOCH.. if version < crate::ir::SCHEMA_VERSION => Ok(frozen_input(version)),
        version if version == crate::ir::SCHEMA_VERSION => crate::canonical::schema(),
        _ => Err("unsupported schema epoch for typed migration origins".into()),
    }
}
