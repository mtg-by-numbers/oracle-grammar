//! Explicit upgrades for persisted normalized JSON and compact authoring payloads.
use crate::movement::legacy::{EntrySpec, EntryState};
use crate::value::{Value, node};
use crate::{ir::*, validate};
mod control_and_subtypes;
mod movement_payloads;
mod play_and_mana;
pub(crate) mod schema;
mod stats_and_damage;
mod typed;
pub(crate) use typed::mapped_read_value;
pub use typed::{
    MappedMigration, abilities_from_194, abilities_from_238, legacy_abilities, mapped_read_json,
};

pub fn input_sites(
    version: u32,
    value: &Value,
) -> Result<std::collections::BTreeMap<String, crate::binding_map::BindingKind>, String> {
    Ok(crate::binding_map::sites(
        schema::input(version)?,
        &crate::ir_schema::Ty::Named("UnifiedCard".into()),
        value,
    ))
}

const MIN_MIGRATION_SCHEMA: u32 = 190;

struct Region {
    source: String,
    moves: Vec<(String, String)>,
}

/// Load current JSON or explicitly upgrade a saved schema from 190 onward.
pub fn read_json(input: &str) -> Result<UnifiedCard, String> {
    let value = crate::json_input::value(input)?;
    match value.get("schema_version").and_then(Value::as_u64) {
        Some(version) if version == u64::from(SCHEMA_VERSION) => checked(value),
        Some(version)
            if (u64::from(MIN_MIGRATION_SCHEMA)..u64::from(SCHEMA_VERSION)).contains(&version) =>
        {
            Ok(typed::upgrade(value, false)?.card)
        }
        _ => Err(format!(
            "saved AST migration requires schema {MIN_MIGRATION_SCHEMA} through {SCHEMA_VERSION}"
        )),
    }
}

fn checked(value: Value) -> Result<UnifiedCard, String> {
    let card: UnifiedCard = crate::value::from_value(&value).map_err(|e| e.to_string())?;
    if crate::value::to_value(&card).map_err(|e| e.to_string())? != value {
        return Err("unknown or missing IR fields during migration".into());
    }
    validate::unified(&card)?;
    for face in &card.faces {
        validate::card(face)?;
    }
    Ok(card)
}

/// Only the unversioned authoring compatibility reader uses these descriptors.
/// Portable current IR never includes the historical entry union.
pub fn legacy_authoring_type(name: &str) -> Option<&'static crate::ir_schema::TypeDef> {
    schema::legacy_authoring().types.get(name)
}

pub(crate) fn legacy_variant_type(
    epoch: u32,
    name: &str,
) -> Option<&'static crate::ir_schema::TypeDef> {
    schema::input(epoch).ok()?.types.get(name)
}

pub(crate) fn upgrade_authoring_variant(
    epoch: u32,
    owner: &str,
    mut value: Value,
) -> Result<Value, String> {
    // The payloads move intact, including compact authoring's binding tags.
    if epoch != 238 {
        return Err("unsupported compatibility constructor epoch".into());
    }
    play_and_mana::variant(owner, &mut value, "")?;
    control_and_subtypes::variant(owner, &mut value, "")?;
    stats_and_damage::variant(owner, &mut value, "")?;
    Ok(value)
}

pub fn upgrade_authoring_movement(
    owner: &str,
    value: &mut Value,
) -> Result<Vec<(String, String)>, String> {
    Ok(movement_payloads::variant(owner, value, "")?
        .into_iter()
        .flat_map(|r| r.moves)
        .collect())
}
