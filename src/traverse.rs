//! Structural edits over already bounded semantic values. Callers explicitly
//! choose which scope edges they cross; replacement values are never revisited.
use crate::model::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Boundary {
    Transparent,
    Filter,
    Target,
    Holder,
    Lexical,
    Reflexive,
    Branch,
    Conditional,
    Ability,
    Mode,
}

pub(crate) fn boundary(value: &Value) -> Boundary {
    boundary_of(
        value.get("$sym").and_then(Value::as_str),
        value.get("kind").and_then(Value::as_str),
        value.get("weight").is_some() && value.get("announcement").is_some(),
    )
}

pub(crate) fn boundary_of(symbol: Option<&str>, kind: Option<&str>, mode: bool) -> Boundary {
    match symbol {
        Some("in_filter") => return Boundary::Filter,
        Some("target") => return Boundary::Target,
        Some("holder") => return Boundary::Holder,
        Some("scope") => return Boundary::Lexical,
        Some("reflexive") => return Boundary::Reflexive,
        Some("kicker_branch" | "additional_branch" | "gift_branch" | "overload_branch") => {
            return Boundary::Branch;
        }
        Some("conditional_ability") => return Boundary::Conditional,
        _ => {}
    }
    if matches!(
        kind,
        Some("Spell" | "Activated" | "Triggered" | "Replacement" | "Static")
    ) {
        Boundary::Ability
    } else if mode {
        Boundary::Mode
    } else {
        Boundary::Transparent
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Visit {
    Children,
    Skip,
}

pub(crate) fn children(value: &mut Value, mut visit: impl FnMut(&mut Value)) {
    match value {
        Value::Object(fields) => fields.values_mut().for_each(&mut visit),
        Value::Array(items) => items.iter_mut().for_each(visit),
        _ => {}
    }
}

pub(crate) fn rewrite(value: &mut Value, visit: &mut impl FnMut(&mut Value) -> Visit) {
    if matches!(visit(value), Visit::Children) {
        children(value, |child| rewrite(child, visit));
    }
}

/// Full structural replacement, deliberately including nested scopes. Captured
/// expressions need this; lexical substitutions must choose their own boundaries.
/// Replacement values are not searched again. Only records and lists on a path to a
/// replaced part are copied: shared parts that hold no `from` stay shared.
pub(crate) fn replace(value: &mut Value, from: &Value, to: &Value) {
    if let Some(replaced) = replaced(value, from, to) {
        *value = replaced;
    }
}

/// `value` with each outermost `from` in it made `to`, or `None` when it holds none.
fn replaced(value: &Value, from: &Value, to: &Value) -> Option<Value> {
    if value == from {
        return Some(to.clone());
    }
    match value {
        Value::Object(fields) => {
            let mut out: Option<crate::model::value::Map<String, Value>> = None;
            for (key, field) in fields {
                if let Some(field) = replaced(field, from, to) {
                    let copy = out.get_or_insert_with(|| fields.clone());
                    if let Some(slot) = copy.get_mut(key) {
                        *slot = field;
                    }
                }
            }
            out.map(Value::Object)
        }
        Value::Array(items) => {
            let mut out: Option<Vec<Value>> = None;
            for (at, item) in items.iter().enumerate() {
                if let Some(item) = replaced(item, from, to) {
                    out.get_or_insert_with(|| items.clone())[at] = item;
                }
            }
            out.map(Value::Array)
        }
        _ => None,
    }
}

/// Whether `value` or any part of it is one `found` picks.
pub(crate) fn any(value: &Value, found: &mut impl FnMut(&Value) -> bool) -> bool {
    found(value)
        || match value {
            Value::Object(fields) => fields.values().any(|field| any(field, found)),
            Value::Array(items) => items.iter().any(|item| any(item, found)),
            _ => false,
        }
}
