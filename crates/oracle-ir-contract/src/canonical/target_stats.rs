//! A snapshot's single object is also its affected-object property owner.
use super::{trace, walk::lossless};
use crate::ir::Operation;
use crate::value::{Value, node};

const STATS: [&str; 2] = ["power", "toughness"];

fn snapshot(operation: &Value) -> Option<(&Value, &[Value])> {
    let args = &operation["args"];
    let objects = &args["affected"]["Objects"];
    if operation["kind"] != "CreateContinuousEffect"
        || args["evaluation"] != "Snapshot"
        || args["duration"] != "EndOfTurn"
        || objects["kind"] != "One"
        || !matches!(
            objects["args"]["kind"].as_str(),
            Some("Target" | "EventSubject")
        )
    {
        return None;
    }
    let changes = args["changes"].as_array().filter(|changes| {
        (1..=4).contains(&changes.len())
            && changes
                .iter()
                .all(|change| matches!(change["kind"].as_str(), Some("Pump" | "GrantKeyword")))
    })?;
    Some((&objects["args"], changes))
}

fn scalar_owner(expr: &Value) -> Option<&Value> {
    let args = &expr["args"];
    (expr["kind"] == "ObjectProperty"
        && args["information"] == "CurrentOrLastKnown"
        && matches!(
            args["property"].as_str(),
            Some("Power" | "Toughness" | "ManaValue")
        ))
    .then_some(&args["object"])
}

/// Signed reductions of a single stat use the same snapshot as a direct stat.
fn property_node(expr: &Value) -> Option<&Value> {
    if scalar_owner(expr).is_some() {
        return Some(expr);
    }
    let [sign, difference] = expr["args"].as_array()?.as_slice() else {
        return None;
    };
    if expr["kind"] != "Multiply"
        || *sign != node!({"kind":"Constant","args":-1})
        || difference["kind"] != "Subtract"
    {
        return None;
    }
    let [property, offset] = difference["args"].as_array()?.as_slice() else {
        return None;
    };
    (offset["kind"] == "Constant" && scalar_owner(property).is_some()).then_some(property)
}

fn matches_owner(expr: &Value, owner: &Value, tracing: bool) -> bool {
    property_node(expr)
        .and_then(scalar_owner)
        .is_some_and(|read| trace::same(read, owner, tracing))
}

fn replace_owner(expr: &mut Value, owner: &Value) {
    let property = if expr["kind"] == "ObjectProperty" {
        expr
    } else {
        &mut expr["args"][1]["args"][0]
    };
    property["args"]["object"] = owner.clone();
}

/// A pump of each stat by the object's own same stat: "double its power" (701.10). Its operand
/// stays `Affected`, which "gets +X/+0, where X is its power" never prints: a negative amount
/// doubles there and is 0 here (107.1b).
fn doubles(pump: &Value) -> bool {
    let own = |stat: &str, name: &str| {
        let expr = &pump["args"][stat];
        (
            scalar_owner(expr).is_some() && expr["args"]["property"] == name,
            *expr == node!({"kind":"Constant","args":0}),
        )
    };
    let (power, toughness) = (own("power", "Power"), own("toughness", "Toughness"));
    (power.0 || power.1) && (toughness.0 || toughness.1) && (power.0 || toughness.0)
}

fn changes_owner(changes: &[Value], owner: &Value, tracing: bool) -> bool {
    changes.iter().any(|change| {
        change["kind"] == "Pump"
            && !doubles(change)
            && STATS
                .iter()
                .any(|stat| matches_owner(&change["args"][stat], owner, tracing))
    })
}

pub(super) fn may_print(operation: &Value) -> bool {
    snapshot(operation).is_some_and(|(target, changes)| changes_owner(changes, target, false))
}

fn rewrite(operation: &mut Value, affected: bool, tracing: bool) -> bool {
    let Some((target, changes)) = snapshot(operation) else {
        return false;
    };
    let implicit = node!({"kind":"Affected"});
    let (from, to) = if affected {
        (target, &implicit)
    } else {
        (&implicit, target)
    };
    if !changes_owner(changes, from, tracing) || lossless::<Operation>(operation, tracing).is_none()
    {
        return false;
    }
    let (from, to) = (from.clone(), to.clone());
    let changes = operation["args"]["changes"]
        .as_array_mut()
        .expect("checked snapshot changes");
    for change in changes
        .iter_mut()
        .filter(|c| c["kind"] == "Pump" && !doubles(c))
    {
        for stat in STATS {
            let expr = &mut change["args"][stat];
            if matches_owner(expr, &from, tracing) {
                replace_owner(expr, &to);
            }
        }
    }
    true
}

pub(super) fn normalize(operation: &mut Value, tracing: bool) {
    rewrite(operation, false, tracing);
}

pub(super) fn print(operation: &mut Value) -> bool {
    rewrite(operation, true, false)
}

// The counted other permanents exclude the fixed holder of a self static.
pub(super) fn exclude_fixed_holder(value: &mut Value, tracing: bool) {
    let args = &value["args"];
    let Some([change]) = args["changes"].as_array().map(Vec::as_slice) else {
        return;
    };
    let power = &change["args"]["power"];
    let toughness = &change["args"]["toughness"];
    let set = &power["args"];
    let filter = &set["args"]["filter"];
    let Some([zero, repeat]) = toughness["args"].as_array().map(Vec::as_slice) else {
        return;
    };
    if args["kind"] != "Ordinary"
        || args["affected"] != node!({"Objects":{"kind":"One","args":{"kind":"Source"}}})
        || change["kind"] != "Pump"
        || power["kind"] != "CountObjects"
        || set["kind"] != "Zone"
        || set["args"]["scope"]["Shared"] != "Battlefield"
        || set["args"]["kind"] != "Permanent"
        || filter["kind"] != "AllOf"
        || toughness["kind"] != "Multiply"
        || *zero != node!({"kind":"Constant","args":0})
        || !trace::same(repeat, power, tracing)
        || lossless::<crate::ir::Ability>(value, tracing).is_none()
    {
        return;
    }
    let old = node!({"kind":"Not","args":{"kind":"SameObject","args":{"kind":"Affected"}}});
    let Some(index) = filter["args"]
        .as_array()
        .and_then(|parts| parts.iter().position(|part| *part == old))
    else {
        return;
    };
    let stats = &mut value["args"]["changes"][0]["args"];
    stats["power"]["args"]["args"]["filter"]["args"][index]["args"]["args"] =
        node!({"kind":"Source"});
    stats["toughness"]["args"][1]["args"]["args"]["filter"]["args"][index]["args"]["args"] =
        node!({"kind":"Source"});
}
