//! Bottom-up upgrades against immutable input epochs, with explicit ID-site origins.
use super::*;
use crate::{
    binding_map::{self, SiteMap},
    ir_schema::{Fields, Schema, Ty, TypeDef},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MappedMigration {
    pub source_version: u32,
    pub card: UnifiedCard,
    pub map: SiteMap,
}

/// Upgrade a saved AST and map the binding sites from its original schema.
pub fn mapped_read_json(input: &str) -> Result<MappedMigration, String> {
    mapped_read_value(crate::json_input::value(input)?)
}

pub(crate) fn mapped_read_value(value: Value) -> Result<MappedMigration, String> {
    match value["schema_version"].as_u64() {
        Some(v) if (u64::from(MIN_MIGRATION_SCHEMA)..u64::from(SCHEMA_VERSION)).contains(&v) => {
            upgrade(value, true)
        }
        Some(v) if v == u64::from(SCHEMA_VERSION) => {
            let card = super::checked(value.clone())?;
            let sites = binding_map::sites(
                super::schema::input(SCHEMA_VERSION)?,
                &Ty::Named("UnifiedCard".into()),
                &value,
            );
            Ok(MappedMigration {
                source_version: SCHEMA_VERSION,
                card,
                map: SiteMap {
                    sites: sites.keys().map(|p| (p.clone(), vec![p.clone()])).collect(),
                    introduced: vec![],
                },
            })
        }
        _ => Err(format!(
            "mapped migration requires schema {MIN_MIGRATION_SCHEMA} through {SCHEMA_VERSION}"
        )),
    }
}
pub(super) fn upgrade(mut value: Value, track: bool) -> Result<MappedMigration, String> {
    let version = value["schema_version"]
        .as_u64()
        .ok_or("legacy IR requires a schema version")? as u32;
    if !matches!(version, MIN_MIGRATION_SCHEMA..SCHEMA_VERSION)
        || value["faces"]
            .as_array()
            .ok_or("legacy IR requires faces")?
            .iter()
            .any(|face| face["schema_version"] != version)
    {
        return Err(format!("legacy IR faces must use schema {version}"));
    }
    let schema = super::schema::input(version)?;
    let ty = Ty::Named("UnifiedCard".into());
    let before = binding_map::sites(schema, &ty, &value);
    let map = track.then(|| SiteMap {
        sites: before
            .keys()
            .map(|p| (p.clone(), vec![p.clone()]))
            .collect(),
        introduced: vec![],
    });
    let mut walker = Walker {
        schema,
        map,
        version,
        work: 0,
    };
    walker.node(&ty, &mut value, "")?;
    let card = super::checked(value)?;
    let map = walker.map.unwrap_or_default();
    if track {
        map.validate(
            &before,
            &binding_map::sites(
                super::schema::input(SCHEMA_VERSION)?,
                &ty,
                &crate::value::to_value(&card).map_err(|e| e.to_string())?,
            ),
        )?;
    }
    Ok(MappedMigration {
        source_version: version,
        card,
        map,
    })
}

/// Upgrade a schema-194 ability list extracted separately from its card.
pub fn abilities_from_194(source: &Value) -> Result<Value, String> {
    upgrade_abilities(source, 194)
}

/// Upgrade an unversioned ability fixture written against the last play layout.
pub fn abilities_from_238(source: &Value) -> Result<Value, String> {
    upgrade_abilities(source, 238)
}

/// Unversioned family and library fixtures use these frozen ability layouts.
pub fn legacy_abilities(source: &Value) -> Result<Value, String> {
    abilities_from_194(source)
        .or_else(|_| abilities_from_238(source))
        .or_else(|_| upgrade_abilities(source, 246))
}

fn upgrade_abilities(source: &Value, version: u32) -> Result<Value, String> {
    let mut value = source.clone();
    let mut walker = Walker {
        schema: super::schema::input(version)?,
        map: None,
        version,
        work: 0,
    };
    walker.node(
        &Ty::Vec(Box::new(Ty::Named("Ability".into()))),
        &mut value,
        "",
    )?;
    Ok(value)
}

fn args_path(path: &str, adjacent: bool, variant: &str) -> String {
    binding_map::pointer(path, if adjacent { "args" } else { variant })
}
fn suffix<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    path.strip_prefix(prefix)
        .filter(|rest| rest.is_empty() || rest.starts_with('/'))
}
struct Walker<'a> {
    schema: &'a Schema,
    map: Option<SiteMap>,
    version: u32,
    work: usize,
}
impl Walker<'_> {
    fn node(&mut self, ty: &Ty, value: &mut Value, path: &str) -> Result<(), String> {
        self.work += 1;
        if self.work > 2_000_000 || path.bytes().filter(|b| *b == b'/').count() > 255 {
            return Err("typed migration walk limit exceeded".into());
        }
        match ty {
            Ty::Option(inner) => {
                if !value.is_null() {
                    self.node(inner, value, path)?;
                }
            }
            Ty::Vec(inner) => {
                for (i, v) in value
                    .as_array_mut()
                    .ok_or_else(|| format!("{path}: expected a list"))?
                    .iter_mut()
                    .enumerate()
                {
                    self.node(inner, v, &binding_map::pointer(path, &i.to_string()))?;
                }
            }
            Ty::Tuple(items) => {
                let values = value.as_array_mut().ok_or("expected a typed tuple")?;
                if items.len() != values.len() {
                    return Err(format!("{path}: tuple length mismatch"));
                }
                for (i, (ty, v)) in items.iter().zip(values).enumerate() {
                    self.node(ty, v, &binding_map::pointer(path, &i.to_string()))?;
                }
            }
            Ty::Opaque => {}
            Ty::Named(name) => {
                let Some(descriptor) = self.schema.types.get(name) else {
                    return Ok(());
                };
                match descriptor {
                    TypeDef::Struct(fields) => {
                        self.fields(fields, value, path)?;
                        if matches!(name.as_str(), "Card" | "UnifiedCard") {
                            value["schema_version"] = node!(SCHEMA_VERSION);
                        }
                        if self.version <= 194 && name == "PlayTerms" {
                            value["cast_filter"] = Value::Null;
                        }
                    }
                    TypeDef::Enum { adjacent, variants } => {
                        let variant = if *adjacent {
                            value["kind"].as_str()
                        } else {
                            value.as_str().or_else(|| {
                                value
                                    .as_object()
                                    .filter(|o| o.len() == 1)
                                    .and_then(|o| o.keys().next().map(String::as_str))
                            })
                        }
                        .ok_or_else(|| format!("{path}: expected {name} constructor"))?
                        .to_string();
                        let fields = &variants
                            .iter()
                            .find(|(n, _)| n == &variant)
                            .ok_or_else(|| format!("{path}: unknown {name}::{variant}"))?
                            .1;
                        if matches!(fields, Fields::Unit) {
                            if *adjacent && value.as_object().is_none_or(|o| o.len() != 1)
                                || !*adjacent && !value.is_string()
                            {
                                return Err(format!("{path}: unexpected unit-variant fields"));
                            }
                            if self.version <= 238 {
                                let owner = format!("{name}::{variant}");
                                self.regions(super::control_and_subtypes::variant(
                                    &owner, value, path,
                                )?);
                                self.regions(super::stats_and_damage::variant(
                                    &owner, value, path,
                                )?);
                            }
                            return Ok(());
                        }
                        if *adjacent && value.as_object().is_none_or(|o| o.len() != 2) {
                            return Err(format!("{path}: unexpected enum fields"));
                        }
                        let args = value
                            .get_mut(if *adjacent { "args" } else { &variant })
                            .ok_or_else(|| format!("{path}: missing variant arguments"))?;
                        let owner = format!("{name}::{variant}");
                        let at = args_path(path, *adjacent, &variant);
                        self.fields(fields, args, &at)?;
                        // Earlier epochs never encoded an exception to target legality.
                        if self.version < 247 && owner == "Ability::Triggered" {
                            args["resolution_exception"] = Value::Null;
                        }
                        if self.version <= 239 {
                            match owner.as_str() {
                                "Operation::AddPhases" => args["anchor"] = Value::Null,
                                "Operation::DistributeCounters" => args["required"] = Value::Null,
                                _ => {}
                            }
                        }
                        // Every count was one player's before `AllPlayers` was added.
                        if self.version <= 242 && owner == "EventSpec::NthEachTurn" {
                            args["count"] = node!("PerPlayer");
                        }
                        if self.version < 236 && owner == "Operation::Retarget" {
                            args["suppress_triggers"] = Value::Null;
                        }
                        if self.version < 201 && owner == "Operation::SeparatePiles" {
                            args["visibility"] = Value::Null;
                        }
                        if self.version <= 194 && owner == "PlayerRule::PlayPermission" {
                            let fields = args.as_object_mut().ok_or("play permission fields")?;
                            let origin = fields.remove("from").ok_or("play permission origin")?;
                            fields.insert("origins".into(), Value::Array(vec![origin]));
                        }
                        if self.version <= 238 {
                            self.regions(super::play_and_mana::variant(&owner, value, path)?);
                            self.regions(super::control_and_subtypes::variant(
                                &owner, value, path,
                            )?);
                            self.regions(super::stats_and_damage::variant(&owner, value, path)?);
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn fields(&mut self, fields: &Fields, value: &mut Value, path: &str) -> Result<(), String> {
        match fields {
            Fields::Unit => {}
            Fields::Tuple(items) if items.len() == 1 => self.node(&items[0], value, path)?,
            Fields::Tuple(items) => self.node(&Ty::Tuple(items.clone()), value, path)?,
            Fields::Named(fields) => {
                let object = value
                    .as_object_mut()
                    .ok_or_else(|| format!("{path}: expected named fields"))?;
                let expected: BTreeSet<_> = fields.iter().map(|(n, _)| n.as_str()).collect();
                let actual: BTreeSet<_> = object.keys().map(String::as_str).collect();
                if actual != expected {
                    return Err(format!("{path}: unknown or missing legacy IR fields"));
                }
                for (name, ty) in fields {
                    self.node(
                        ty,
                        object.get_mut(name).unwrap(),
                        &binding_map::pointer(path, name),
                    )?;
                }
            }
        }
        Ok(())
    }
    fn regions(&mut self, regions: Vec<Region>) {
        if let Some(map) = &mut self.map {
            for region in regions {
                remap(map, &region.source, &region.moves);
            }
        }
    }
}
fn remap(map: &mut SiteMap, source: &str, moves: &[(String, String)]) {
    for destinations in map.sites.values_mut() {
        let mut next = vec![];
        for destination in destinations.iter() {
            if suffix(destination, source).is_none() {
                next.push(destination.clone());
                continue;
            }
            for (from, to) in moves {
                if let Some(rest) = suffix(destination, from) {
                    next.push(format!("{to}{rest}"));
                }
            }
        }
        next.sort();
        next.dedup();
        *destinations = next;
    }
}
