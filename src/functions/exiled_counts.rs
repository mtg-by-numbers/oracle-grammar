//! "Cards exiled this way" reads the objects that an earlier move put into
//! exile. The transition set has the same shape as "returned this way", so the
//! words are proved against the producing operation once results are bound.
use crate::model::value::{Value, node};
use crate::pattern::{Bindings, Pattern};
use std::collections::BTreeSet;

pub(crate) const NAME: &str = "exiled_this_way";
const MARK: &str = "$exiled_this_way";

pub(crate) fn mark(value: &Value) -> Result<Value, String> {
    super::branch_bounds(value)?;
    if value["kind"] != "Transition" {
        return Err("@exiled_this_way marks a transition set".into());
    }
    let mut value = value.clone();
    value[MARK] = node!(true);
    Ok(value)
}

/// Printing cannot see the producer; reparsing proves it.
pub(crate) fn unify<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let [inner] = args else { return Vec::new() };
    if value["kind"] != "Transition" || super::branch_bounds(value).is_err() {
        return Vec::new();
    }
    inner.unify(value, bindings)
}

/// Every marked set must read an operation that moves objects into exile.
pub(crate) fn resolve(ability: &mut Value) -> Result<(), String> {
    super::branch_bounds(ability)?;
    let mut exiles = BTreeSet::new();
    let mut work = 262_144;
    collect(ability, &mut exiles, 0, &mut work)?;
    check(ability, &exiles, 0, &mut work)
}

fn exiles(operation: &Value, depth: usize) -> bool {
    depth < 8
        && match operation["kind"].as_str() {
            Some("ExileLibraryUntil") => true,
            Some("WithSelections") => exiles(&operation["args"]["action"], depth + 1),
            _ => operation["args"]["destination"].get("Exile").is_some(),
        }
}

fn collect(
    value: &Value,
    found: &mut BTreeSet<u64>,
    depth: usize,
    work: &mut usize,
) -> Result<(), String> {
    if depth > 128 || *work == 0 {
        return Err("exiled-count producer limit".into());
    }
    *work -= 1;
    if value["kind"] == "Effect"
        && let Some(result) = value["args"]["result"].as_u64()
        && exiles(&value["args"]["operation"], 0)
    {
        found.insert(result);
    }
    match value {
        Value::Object(fields) => fields
            .values()
            .try_for_each(|child| collect(child, found, depth + 1, work)),
        Value::Array(items) => items
            .iter()
            .try_for_each(|child| collect(child, found, depth + 1, work)),
        _ => Ok(()),
    }
}

fn check(
    value: &mut Value,
    exiles: &BTreeSet<u64>,
    depth: usize,
    work: &mut usize,
) -> Result<(), String> {
    if depth > 128 || *work == 0 {
        return Err("exiled-count reference limit".into());
    }
    *work -= 1;
    if let Some(fields) = value.as_object_mut()
        && fields.remove(MARK).is_some()
    {
        let result = fields
            .get("args")
            .and_then(|args| args.get("result"))
            .and_then(Value::as_u64);
        if !result.is_some_and(|result| exiles.contains(&result)) {
            return Err("cards exiled this way need an earlier exile".into());
        }
    }
    match value {
        Value::Object(fields) => fields
            .values_mut()
            .try_for_each(|child| check(child, exiles, depth + 1, work)),
        Value::Array(items) => items
            .iter_mut()
            .try_for_each(|child| check(child, exiles, depth + 1, work)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ability(destination: Value) -> Value {
        let mut count =
            mark(&node!({"kind":"Transition","args":{"result":0,"phase":"After"}})).unwrap();
        count = node!({"kind":"CountObjects","args":count});
        node!({"kind":"Spell","args":{"body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"Move","args":{
                "objects":{"kind":"Any"},"destination":destination}}}},
            {"kind":"Effect","args":{"result":1,"operation":{"kind":"GainLife","args":{
                "amount":count}}}}
        ]}}})
    }

    #[test]
    fn only_an_exile_can_be_counted_as_exiled() {
        let mut exiled = ability(node!({"Exile":{"visibility":"FaceUp"}}));
        resolve(&mut exiled).unwrap();
        assert!(!exiled.to_string().contains(MARK));
        let mut returned = ability(node!({"Battlefield":{"controller":"Owner"}}));
        assert!(resolve(&mut returned).is_err());
    }
}
