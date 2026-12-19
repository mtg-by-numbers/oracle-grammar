//! What the pattern functions compute, and how each is undone when printing:
//! conjunction, `@times`, `@apply`, `@where`, `@plus_one` and `@negate`.
use crate::model::value::Value;
use crate::pattern::{Bindings, Pattern};

pub(crate) mod arrival;
pub(crate) mod attachment_view;
pub(crate) mod backup;
mod branches;
pub(crate) mod capture_amount;
pub(crate) mod class_levels;
pub(crate) mod computed_condition;
pub(crate) mod conditional;
pub(crate) mod contextual_reminder;
mod continuous;
pub(crate) mod copy_subject;
mod costs;
pub(crate) mod counts;
pub(crate) mod damage_recipients;
pub(crate) mod definitions;
pub(crate) mod exiled_counts;
pub(crate) mod integer_interval;
pub(crate) mod introduced_names;
pub(crate) mod number_condition;
pub(crate) mod overload;
pub(crate) mod payment;
pub(crate) mod unordered;
pub(crate) use branches::{
    Choice, beheld_kind, branch_bounds, casting_branch, gift_independent_modal, unify_branch,
    value_bounds,
};
pub(crate) use costs::{guard_cost, guard_counter_price, unify_cost_guard, unify_counter_price};
mod contracts;
pub(crate) mod entering;
mod events;
pub(crate) mod filter_union;
mod keywords;
pub(crate) mod literal_mana;
mod mana;
pub(crate) mod mana_restriction;
pub(crate) mod trigger_batches;
pub(crate) use mana::{mana_options, unify_mana};
pub(crate) mod ability_labels;
mod objects;
pub(crate) mod optional_scope;
pub(crate) mod relative_modifiers;
mod repeated;
pub(crate) mod repeated_damage_actor;
pub(crate) mod saga_chapters;
pub(crate) mod shared_statics;
pub(crate) mod support;
pub(crate) mod target_scopes;
mod tokens;
pub(crate) mod unregenerable;
pub(crate) mod value_snapshot;
pub(crate) use continuous::{parts as continuous_parts, unify_parts as unify_continuous_parts};
pub(crate) use continuous::{
    retain_animation, retain_animation_types, unify_retained_animation,
    unify_retained_animation_types,
};
pub(crate) use contracts::checked_call;
pub(crate) use events::{either_event, unify_either_event};
pub(crate) use keywords::{keyword_list, keyword_list_type, unify_keyword_list};
pub(crate) use objects::{unify_zone, zone_card_operand, zone_members};
pub(crate) use repeated::unify_agree;
pub(crate) use tokens::{unify_appended_token_abilities, unify_token_abilities};

pub(crate) fn conjuncts(value: Value, out: &mut Vec<Value>) {
    crate::semantic_values::conjuncts(&crate::semantic_values::OwnedValues, value, out);
}

/// `@and`: the conjunction of filters as the IR holds it, flat, with no `All` of one.
pub(crate) fn conjunction(parts: Vec<Value>) -> Value {
    crate::semantic_values::conjunction(&mut crate::semantic_values::OwnedValues, parts)
        .expect("owned value construction cannot fail")
}

pub(crate) fn subset(items: &[Value], mask: usize, keep: bool) -> Value {
    let chosen: Vec<Value> = items
        .iter()
        .enumerate()
        .filter(|(index, _)| (mask >> index & 1 == 1) == keep)
        .map(|(_, item)| item.clone())
        .collect();
    conjunction(chosen)
}

pub(crate) fn constant(value: &Value) -> Option<i64> {
    (value.get("kind")? == "Constant")
        .then(|| value.get("args")?.as_i64())
        .flatten()
}

pub(crate) fn unify_times<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let [factor, count] = args else {
        return Vec::new();
    };
    let mut solutions = Vec::new();
    if value.get("kind").and_then(Value::as_str) == Some("Multiply")
        && let Some([first, second]) = value["args"].as_array().map(Vec::as_slice)
    {
        for b in factor.unify(first, bindings.clone()) {
            solutions.extend(count.unify(second, b));
        }
    }
    for b in factor.unify_made(
        &crate::model::value::node!({"kind": "Constant", "args": 1}),
        &bindings,
    ) {
        solutions.extend(count.unify(value, b));
    }
    solutions
}

/// A subject as a value: the mention that introduces a target and one that
/// refers to it are the same player.
/// Sentence edits that rewrite the instructions they wrap.
pub(crate) fn sentence_edit(name: &str, args: &[Value]) -> Result<Value, String> {
    match (name, args) {
        ("repeated_damage_actor", [instruction]) => {
            branch_bounds(instruction)?;
            repeated_damage_actor::capture(instruction.clone())
        }
        ("unregenerable_one" | "unregenerable_each", [clause, noun]) => {
            unregenerable::capture(clause.clone(), noun, name == "unregenerable_one")
        }
        _ => Err(format!("@{name} arguments")),
    }
}

pub(crate) fn unify_sentence_edit<'p, 'v>(
    name: &str,
    args: &'p [crate::pattern::Pattern],
    value: &'v Value,
    bindings: crate::pattern::Bindings<'p, 'v>,
) -> Vec<crate::pattern::Bindings<'p, 'v>> {
    match name {
        "repeated_damage_actor" => repeated_damage_actor::unify(args, value, bindings),
        _ => unregenerable::unify(args, value, bindings, name == "unregenerable_one"),
    }
}

pub(crate) fn plain(value: &Value) -> Value {
    match value {
        Value::Object(object) => {
            if value.get("$sym").and_then(Value::as_str) == Some("target") {
                return value["args"][0]["slot"].clone();
            }
            Value::Object(object.iter().map(|(k, v)| (k.clone(), plain(v))).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(plain).collect()),
        other => other.clone(),
    }
}

/// A keyword action calls its player set `actor`; the other player verbs use
/// `players`. Only the immediate operation participates, never a nested holder.
fn subject_field(operation: &Value) -> &'static str {
    if operation["kind"] == "Keyword" {
        "actor"
    } else {
        "players"
    }
}

/// Going backward, the first verb supplies the shared player set. Every verb
/// acting on that set takes it as `@subject`, including mixed field spellings.
pub(crate) fn unify_apply<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let [subject, body] = args else {
        return Vec::new();
    };
    let marker = crate::model::value::node!({"$sym": "subject", "args": [], "at": 0});
    // One operation on its own, not yet an instruction.
    if value.get("args").is_some() {
        let field = subject_field(value);
        let Some(players) = value.get("args").and_then(|a| a.get(field)) else {
            return Vec::new();
        };
        let mut abstracted = value.clone();
        abstracted["args"][field] = marker;
        return subject
            .unify(players, bindings)
            .into_iter()
            .flat_map(|b| body.unify_made(&abstracted, &b))
            .collect();
    }
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    // An eager scalar capture can precede the first verb. It has no actor;
    // the following Draw/Discard still share the written clause's subject.
    let Some(players) = items
        .iter()
        .find(|item| {
            item.pointer("/args/operation/kind")
                .is_none_or(|kind| kind != "BindValue")
        })
        .and_then(|item| {
            let operation = item.pointer("/args/operation")?;
            operation.get("args")?.get(subject_field(operation))
        })
    else {
        return Vec::new();
    };
    let mut abstracted = items.clone();
    let same = plain(players);
    for item in &mut abstracted {
        let Some(operation) = item.pointer_mut("/args/operation") else {
            continue;
        };
        let key = subject_field(operation);
        if let Some(field) = operation.get_mut("args").and_then(|args| args.get_mut(key))
            && plain(field) == same
        {
            *field = marker.clone();
        }
    }
    let abstracted = Value::Array(abstracted);
    subject
        .unify(players, bindings)
        .into_iter()
        .flat_map(|b| body.unify_made(&abstracted, &b))
        .collect()
}

pub(crate) fn is_x(value: &Value) -> bool {
    value.get("kind").and_then(Value::as_str) == Some("AnnouncedX")
}

/// `@where`: a sentence's `X` is the value its `where X is` clause names.
pub(crate) fn substituted(body: Value, value: &Value) -> Value {
    substituted_value(&mut crate::semantic_values::OwnedValues, &body, value)
        .expect("owned X operands can be edited")
}

fn substituted_value<S: crate::semantic_values::SemanticValues>(
    values: &mut S,
    body: &S::Item,
    value: &S::Item,
) -> Result<S::Item, S::Error> {
    // The definition's references remain outside any filter receiving X.
    let marked = definition_reference(values, value)?;
    let value = marked.as_ref().unwrap_or(value);
    Ok(values
        .children_edit(body, |values, child, _| replace_x(values, child, value))?
        .unwrap_or_else(|| body.clone()))
}

fn definition_reference<S: crate::semantic_values::SemanticValues>(
    values: &mut S,
    value: &S::Item,
) -> Result<Option<S::Item>, S::Error> {
    use crate::traverse::Boundary;
    let name = values.tag(value, "$sym");
    if matches!(
        crate::traverse::boundary_of(name, values.tag(value, "kind"), false),
        Boundary::Filter
            | Boundary::Holder
            | Boundary::Lexical
            | Boundary::Reflexive
            | Boundary::Target
    ) {
        return Ok(None);
    }
    let name = match name {
        Some("it") => Some("defined_it"),
        Some("that_object") => Some("defined_object"),
        Some("named_object") => Some("defined_named_object"),
        Some("that_player" | "that_player_literal") => Some("defined_player"),
        _ => None,
    };
    let edited = values.children_edit(value, |values, child, _| {
        definition_reference(values, child)
    })?;
    if let Some(name) = name {
        let name = values.text(name)?;
        return values
            .set_field(edited.as_ref().unwrap_or(value), "$sym", name)
            .map(Some);
    }
    Ok(edited)
}

fn replace_x<S: crate::semantic_values::SemanticValues>(
    values: &mut S,
    node: &S::Item,
    value: &S::Item,
) -> Result<Option<S::Item>, S::Error> {
    if values.tag(node, "kind") == Some("AnnouncedX") {
        let value = if number_condition::written_x(values, node) {
            number_condition::written_amount_value(values, value)?
        } else {
            value.clone()
        };
        return Ok(Some(value));
    }
    values.children_edit(node, |values, child, _| replace_x(values, child, value))
}

pub(crate) fn sets_both_base_stats(change: &Value) -> bool {
    sets_base_stats(&crate::semantic_values::OwnedValues, change)
}

fn sets_base_stats<S: crate::semantic_values::SemanticValues>(
    values: &S,
    change: &S::Item,
) -> bool {
    let Some(args) = values.field(change, "args") else {
        return false;
    };
    values.tag(change, "kind") == Some("SetBasePowerToughness")
        && ["power", "toughness"].into_iter().all(|field| {
            values
                .field(args, field)
                .is_some_and(|item| !values.equal(item, &values.null()))
        })
}

/// The typed `Expr` operands of one node that a `where X is` clause can name.
/// Each position is one the IR types as `Expr`; arbitrary numeric fields and
/// source or affected metadata are not where-clause values.
fn expr_slots(node: &Value) -> Vec<&Value> {
    let args = &node["args"];
    let mut slots = Vec::new();
    match node["kind"].as_str() {
        // `-X/-X`: X names the amount under the minus sign, never a negative.
        Some("Pump" | "SetBasePowerToughness") => {
            for key in ["power", "toughness"] {
                if args[key].is_null() {
                    continue;
                }
                slots.push(match &args[key] {
                    negated
                        if negated["kind"] == "Multiply"
                            && constant(&negated["args"][0]) == Some(-1) =>
                    {
                        &negated["args"][1]
                    }
                    item => item,
                });
            }
        }
        // A looked-at or revealed slice owns its count; other Take consumers
        // keep their own count spellings.
        Some("LookAt" | "Reveal") if args["objects"]["kind"] == "Take" => {
            slots.push(&args["objects"]["args"]["count"]);
        }
        Some("Conjure" | "RevealFromHand") => slots.push(&args["count"]),
        // `up to X cards`: a chosen count.
        Some("ChooseObjects") => slots.extend(
            args["count"]
                .as_object()
                .into_iter()
                .flat_map(|count| count.values()),
        ),
        // `X plus 1`: X names the part of the sum before its constant.
        Some("Add") => {
            if let Some([part, last]) = args.as_array().map(Vec::as_slice)
                && constant(last).is_some()
            {
                slots.push(part);
            }
        }
        _ => {}
    }
    // The initial copiable stats of a Defined token recipe.
    if let Some(stats) = node["Defined"]["power_toughness"].as_array() {
        slots.extend(stats);
    }
    // A target slot's count and the total divided among its targets.
    if let (Some(count), Some(total)) = (node["count"].as_object(), node.get("distribute"))
        && node.get("slot").is_some()
    {
        slots.extend(count.values());
        slots.push(total);
    }
    // A damage shield's total, and how many times an action repeats.
    for key in ["TotalDamage", "DamageToEach", "times"] {
        slots.extend(node.get(key));
    }
    slots
}

/// What a `where X is` clause could have named: each computed number in the body.
pub(crate) fn computed_numbers(node: &Value, out: &mut Vec<Value>) {
    match node {
        Value::Object(object) => {
            for item in expr_slots(node) {
                if item.get("kind").is_some() && constant(item).is_none() && !out.contains(item) {
                    out.push(item.clone());
                }
            }
            for (key, item) in object {
                let payment_x = key == "x" && object.contains_key("mana");
                if (payment_x || matches!(key.as_str(), "amount" | "value" | "right"))
                    && item.get("kind").is_some()
                    && (payment_x || constant(item).is_none())
                    && !out.contains(item)
                {
                    out.push(item.clone());
                }
                computed_numbers(item, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| computed_numbers(item, out)),
        _ => {}
    }
}

pub(crate) fn replaced(mut node: Value, from: &Value, to: &Value) -> Value {
    crate::traverse::replace(&mut node, from, to);
    node
}

/// Going backward, any computed number may be the one `X` stands for.
pub(crate) fn unify_where<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let [body, amount] = args else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    computed_numbers(value, &mut candidates);
    let x = crate::model::value::node!({"kind": "AnnouncedX"});
    let mut solutions = value_snapshot::unify_shared(args, value, bindings.clone());
    for candidate in candidates {
        if is_x(&candidate) {
            continue;
        }
        let abstracted = replaced(value.clone(), &candidate, &x);
        if !matches!(value_snapshot::required(&abstracted, &candidate), Ok(false)) {
            continue;
        }
        for b in amount.unify_made(&candidate, &bindings) {
            solutions.extend(body.unify_made(&abstracted, &b));
        }
    }
    solutions
}

/// `@plus_one`: a count of others that excludes the object itself.
pub(crate) fn incremented(value: &Value) -> Result<Value, String> {
    constant(value)
        .and_then(|n| n.checked_add(1))
        .map(|n| crate::model::value::node!({"kind": "Constant", "args": n}))
        .ok_or_else(|| "the total must fit after adding one to the constant count".to_string())
}

pub(crate) fn unify_plus_one<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let [inner] = args else {
        return Vec::new();
    };
    match constant(value) {
        Some(n) if n > 0 => inner.unify_made(
            &crate::model::value::node!({"kind": "Constant", "args": n - 1}),
            &bindings,
        ),
        _ => Vec::new(),
    }
}

pub(crate) fn unify_subtype_name<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let [inner] = args else {
        return Vec::new();
    };
    let filter = crate::model::value::node!({"kind": "Subtype", "args": value});
    inner.unify_made(&filter, &bindings)
}

/// `@negate`: a loyalty cost's minus sign.
pub(crate) fn negated(value: &Value) -> Value {
    match constant(value) {
        Some(number) => crate::model::value::node!({"kind": "Constant", "args": -number}),
        None => crate::model::value::node!({"kind": "Multiply", "args": [
            {"kind": "Constant", "args": -1}, value
        ]}),
    }
}

pub(crate) fn unify_negate<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let [inner] = args else {
        return Vec::new();
    };
    let positive = match constant(value) {
        // Oracle writes `-2/-0`, so zero has a minus sign to print as well.
        Some(number) if number <= 0 => {
            crate::model::value::node!({"kind": "Constant", "args": -number})
        }
        Some(_) => return Vec::new(),
        None => match value["args"].as_array().map(Vec::as_slice) {
            Some([factor, item]) if constant(factor) == Some(-1) => item.clone(),
            _ => return Vec::new(),
        },
    };
    inner.unify_made(&positive, &bindings)
}

/// The inverse of `@and` of two parts: every split of the conjuncts.
pub(crate) fn unify_and<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let mut items = Vec::new();
    conjuncts(value.clone(), &mut items);
    if items.len() > 10 {
        return Vec::new();
    }
    unify_conjuncts(args, &items, bindings)
}

/// Deal the conjuncts out among the arguments, in every way that fits.
pub(crate) fn unify_conjuncts<'p, 'v>(
    args: &'p [Pattern],
    items: &[Value],
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let [first, rest @ ..] = args else {
        return Vec::new();
    };
    let shapes = crate::pattern::root_shapes::of_pattern(first);
    let fits = |mask: usize| {
        shapes.as_ref().is_none_or(|shapes| {
            subset_shape(items, mask).is_none_or(|shape| shapes.contains(&shape))
        })
    };
    // A split ruled out by its shape matches nothing: debug builds try it anyway.
    let ruled_out = |mask: usize| {
        let out = !fits(mask);
        debug_assert!(
            !out || first
                .unify_made(&subset(items, mask, true), &bindings)
                .is_empty()
        );
        out
    };
    if rest.is_empty() {
        if ruled_out(usize::MAX) {
            return Vec::new();
        }
        return first.unify_made(&subset(items, usize::MAX, true), &bindings);
    }
    let mut solutions = Vec::new();
    for mask in 0..(1usize << items.len()) {
        if ruled_out(mask) {
            continue;
        }
        let found = first.unify_made(&subset(items, mask, true), &bindings);
        if found.is_empty() {
            continue;
        }
        let remaining: Vec<Value> = items
            .iter()
            .enumerate()
            .filter(|(index, _)| mask >> index & 1 == 0)
            .map(|(_, item)| item.clone())
            .collect();
        for found in found {
            solutions.extend(unify_conjuncts(rest, &remaining, found));
        }
    }
    solutions
}

/// The root shape of [`subset`] of these flat conjuncts, before it is built. A part
/// that is a symbol or a word keeps every conjunction a list, even of one.
pub(crate) fn subset_shape(
    items: &[Value],
    mask: usize,
) -> Option<crate::pattern::root_shapes::Shape> {
    use crate::pattern::root_shapes::{self, of_value};
    let mut chosen = items
        .iter()
        .enumerate()
        .filter(|(index, _)| mask >> index & 1 == 1)
        .map(|(_, item)| item);
    if chosen
        .clone()
        .any(|item| item.get("$sym").is_some() || item.is_string())
    {
        return Some(root_shapes::kind("AllOf"));
    }
    // Nested conjunctions are flattened, so what one becomes is not known from its root.
    if chosen
        .clone()
        .any(|item| matches!(item["kind"].as_str(), Some("Any" | "AllOf")))
    {
        return None;
    }
    match (chosen.next(), chosen.next()) {
        (None, _) => Some(root_shapes::kind("Any")),
        (Some(only), None) => of_value(only),
        _ => Some(root_shapes::kind("AllOf")),
    }
}

/// Symbols whose inverse is [`unify_continuous`].
pub(crate) fn has_continuous_inverse(name: &str) -> bool {
    matches!(
        name,
        "defining_static"
            | "defining_changes"
            | exiled_counts::NAME
            | "retain_animation_types"
            | "retain_animation"
    )
}

// Context metadata, retention and proved-later markers share one bounded inverse.
pub(crate) fn unify_continuous<'p, 'v>(
    name: &str,
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    match name {
        "defining_static" | "defining_changes" => definitions::unify(name, args, value, bindings),
        exiled_counts::NAME => exiled_counts::unify(args, value, bindings),
        "retain_animation_types" => unify_retained_animation_types(args, value, bindings),
        "retain_animation" => unify_retained_animation(args, value, bindings),
        _ => Vec::new(),
    }
}

/// Forward checks for operands whose lexical contracts constrain their scope.
pub(crate) fn checked_operand(name: &str, operand: &Value) -> Result<Value, String> {
    match name {
        "blocker_exception" => filter_union::blocker_exception(operand),
        "postposed_choice" => conditional::postposed_choice(operand),
        "optional_action_program" => optional_scope::action_program(operand),
        "may_command_program" => optional_scope::may_command_program(operand),
        _ => Err(format!("unknown guarded operand {name}")),
    }
}

#[cfg(test)]
mod conjure_count_inverse_tests {
    use super::*;
    use crate::model::value::node;
    #[test]
    fn computed_numbers_owns_conjure_count_but_not_arbitrary_count_metadata() {
        let value = node!({"kind":"CountCounters","args":{
            "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"EventSubject"}}},
            "kind":{"Named":"OilCounter"},"information":"CurrentOrLastKnown"}});
        let body = node!({"kind":"Conjure","args":{"count":value}});
        let mut candidates = Vec::new();
        computed_numbers(&body, &mut candidates);
        assert_eq!(candidates, vec![value.clone()]);
        computed_numbers(
            &node!({"kind":"Pump","args":{"power":value,"toughness":value}}),
            &mut candidates,
        );
        assert_eq!(candidates, vec![value.clone()]);
        let mut unrelated = Vec::new();
        computed_numbers(
            &node!({"kind":"UnrelatedMetadata","args":{"count":value}}),
            &mut unrelated,
        );
        assert!(unrelated.is_empty());
        computed_numbers(
            &node!({"kind":"Conjure","args":{"count":{"kind":"Constant","args":3}}}),
            &mut unrelated,
        );
        assert!(unrelated.is_empty());
    }

    #[test]
    fn target_counts_totals_base_stats_shields_and_repeats_are_where_values() {
        let value = node!({"kind":"CountPlayers","args":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}});
        let other = node!({"kind":"CountObjects","args":{"kind":"Any"}});
        let spec =
            node!({"slot":0,"count":{"UpTo":value},"distribute":other,"filter":{"kind":"Any"}});
        let mut candidates = Vec::new();
        computed_numbers(&spec, &mut candidates);
        assert_eq!(candidates, vec![value.clone(), other.clone()]);
        let mut more = Vec::new();
        for node in [
            node!({"kind":"SetBasePowerToughness","args":{"power":value,"toughness":value}}),
            node!({"TotalDamage":value}),
            node!({"Investigate":{"times":value}}),
            node!({"kind":"RevealFromHand","args":{"count":value}}),
        ] {
            computed_numbers(&node, &mut more);
            assert_eq!(more, vec![value.clone()], "{node}");
            more.clear();
        }
        // A count without a target slot is not one.
        computed_numbers(
            &node!({"count":{"UpTo":value},"distribute":null}),
            &mut more,
        );
        assert!(more.is_empty());
    }
}
