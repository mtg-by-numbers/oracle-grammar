//! Typed edits for the literal subset of the older operand-based changes.
use crate::ir::{Change, Operand, SubtypeEdit, SubtypeReplacement};
use crate::mtg_types::{EnchantmentType, LandType};

fn literal<T: oracle_ir::tree::FromTree>(value: &Operand, domain: &str) -> Option<T> {
    let Operand::Vocabulary { family, form } = value else {
        return None;
    };
    (family == domain).then_some(())?;
    crate::value::from_value(crate::value::Value::String(form.clone())).ok()
}

pub(crate) fn land_replacement(value: &Operand) -> Option<SubtypeEdit> {
    let types: Vec<LandType> = match value {
        Operand::List(list) if !list.is_empty() => {
            let mut out = Vec::with_capacity(list.len());
            for item in list {
                out.push(literal(item, "LandType")?);
            }
            out
        }
        single => vec![literal(single, "LandType")?],
    };
    Some(SubtypeEdit::Replace(SubtypeReplacement::Land(types)))
}

pub(crate) fn enchantment_addition(value: &Operand) -> Option<SubtypeEdit> {
    let kind: EnchantmentType = literal(value, "EnchantmentType")?;
    Some(SubtypeEdit::Add(vec![crate::subtype::enchantment_type(
        &kind,
    )]))
}

pub(super) fn set_land_type(value: &Operand) -> Change {
    land_replacement(value).map_or_else(
        || Change::SetLandType(Box::new(value.clone())),
        Change::Subtypes,
    )
}

pub(super) fn add_enchantment_type(value: &Operand) -> Change {
    enchantment_addition(value).map_or_else(
        || Change::AddEnchantmentType(Box::new(value.clone())),
        Change::Subtypes,
    )
}
