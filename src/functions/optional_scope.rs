//! Preserve one declared optional action across an explicit conjunction.
use crate::model::canonical::resolution_payments::hand_discard;
use crate::model::value::{Value, node};
use crate::pattern::{Bindings, Pattern, UnifyCtx, bind};
use crate::semantic_values::{OwnedValues, SemanticValues};
use std::borrow::Cow;

fn controller() -> Value {
    node!({"kind":"One","args":{"kind":"AbilityController"}})
}

// The simple sequence guards inspect only fixed-depth direct operands. The existing semantic
// parser/native input bounds still own nested bytes/depth; these list operations
// add no recursive walk and use the existing semantic-node ceiling.
fn instructions(value: &Value) -> Result<&[Value], String> {
    let items = value.as_array().ok_or("expected instruction list")?;
    if items.len() > 16_384 {
        return Err("instruction-list semantic work bound".into());
    }
    Ok(items)
}

fn controller_draw(instruction: &Value) -> bool {
    instruction["kind"] == "Effect"
        && instruction["args"]["operation"]["kind"] == "Draw"
        && instruction["args"]["operation"]["args"]["players"] == controller()
}

fn untap_and_remove_from_combat(body: &[Value], tail: &[Value]) -> bool {
    let ([untap], Some(remove)) = (body, tail.first()) else {
        return false;
    };
    let untap_operation = &untap["args"]["operation"];
    let remove_operation = &remove["args"]["operation"];
    untap["kind"] == "Effect"
        && untap_operation["kind"] == "SetTapped"
        && untap_operation["args"]["tapped"] == false
        && remove["kind"] == "Effect"
        && remove_operation["kind"] == "Keyword"
        && remove_operation["args"]["action"]
            .get("RemoveFromCombat")
            .is_some()
}

// The shared actor extends through an actorless control change referring to
// the one object being untapped. An explicitly written actor has its own clause.
fn untap_and_gain_control(body: &[Value], tail: &[Value]) -> bool {
    let ([untap], Some(control)) = (body, tail.first()) else {
        return false;
    };
    let untap_operation = &untap["args"]["operation"];
    let target = &untap_operation["args"]["objects"];
    let change = &control["args"]["operation"];
    if untap["kind"] != "Effect"
        || untap_operation["kind"] != "SetTapped"
        || untap_operation["args"]["tapped"] != false
        || target["kind"] != "One"
        || target["args"]["kind"] != "Target"
        || target["args"]["args"]["index"] != 0
        || control["kind"] != "Effect"
        || change["$sym"] != "implicit_control_change"
    {
        return false;
    }
    let control_operation = &change["args"][0];
    let objects = &control_operation["args"]["affected"]["Objects"];
    let mut reference = &objects["args"];
    if reference["$sym"] == "member_count_it" {
        reference = &reference["args"][0];
    }
    control_operation["kind"] == "CreateContinuousEffect"
        && objects["kind"] == "One"
        && reference["$sym"] == "it"
}

fn compound(mut actions: &[Value]) -> bool {
    while let [only] = actions {
        if only["kind"] != "Group" {
            break;
        }
        let Some(inner) = only["args"]["instructions"].as_array() else {
            return false;
        };
        actions = inner;
    }
    matches!(actions, [discard, draw] if hand_discard(discard) && controller_draw(draw))
}

/// `You may exile it and collect evidence 4. If you do, ...`: the check reads the
/// whole option, so `and` cannot end the option before a payment it checks.
fn split_optional(head: &[Value], tail: &[Value]) -> bool {
    let [head] = head else { return false };
    if head["kind"] != "Optional" || head["args"]["decider"] != node!({"kind":"AbilityController"})
    {
        return false;
    }
    let body = head["args"]["body"]["instructions"].as_array();
    let discard =
        body.is_some_and(|body| matches!(body.as_slice(), [discard] if hand_discard(discard)));
    discard && tail.first().is_some_and(controller_draw)
        || body.is_some_and(|body| {
            untap_and_remove_from_combat(body, tail) || untap_and_gain_control(body, tail)
        })
        || checked_payment(&tail[..tail.len().min(2)])
}

// A fronted next end step governs both actions conjoined in this sentence.
fn split_delayed_self_return(head: &[Value], tail: &[Value]) -> bool {
    let ([delayed], [returning]) = (head, tail) else {
        return false;
    };
    let d = &delayed["args"]["operation"];
    let m = &returning["args"]["operation"];
    let arguments = &d["args"];
    let Some([life]) = arguments["body"]["instructions"]
        .as_array()
        .map(Vec::as_slice)
    else {
        return false;
    };
    let mut moved = &m["args"]["objects"];
    if moved["$sym"] == "exile_followup" {
        moved = &moved["args"][0];
    }
    delayed["kind"] == "Effect"
        && d["kind"] == "CreateDelayedTrigger"
        && arguments["event"] == node!({"Turn":{"point":"EndStepBegins","players":{"kind":"All"}}})
        && arguments["start"] == "Immediately"
        && arguments["expires"].is_null()
        && arguments["intervening_if"].is_null()
        && life["kind"] == "Effect"
        && life["args"]["operation"]["kind"] == "LoseLife"
        && life["args"]["operation"]["args"]["players"] == controller()
        && returning["kind"] == "Effect"
        && m["kind"] == "Move"
        && m["args"]["destination"].get("OwnersHand").is_some()
        && moved["kind"] == "One"
        && moved["args"]["$sym"] == "self"
}

// A fronted duration governs the coordinated grant. The shared-duration
// production supplies both effects. A period still starts a new scope.
fn split_timed_grant(head: &[Value], tail: &[Value]) -> bool {
    let ([first], Some(second)) = (head, tail.first()) else {
        return false;
    };
    let marked = &first["args"]["operation"];
    let grant = &second["args"]["operation"];
    marked["$sym"] == "independent_sentence"
        && marked["args"][0]["kind"] == "CreateContinuousEffect"
        && grant["kind"] == "CreateContinuousEffect"
        && grant["args"]["duration"] == "Indefinite"
        && grant["args"]["evaluation"] == "Snapshot"
        && grant["args"]["changes"][0]["kind"] == "GrantKeyword"
}

/// `Then if it has no counters on it, sacrifice it and you gain 4 life`: a condition
/// governs to the end of its sentence, so `and` never ends it.
fn forbidden_join(head: &[Value], tail: &[Value]) -> bool {
    split_optional(head, tail)
        || split_timed_grant(head, tail)
        || split_delayed_self_return(head, tail)
        || head.last().is_some_and(|last| last["kind"] == "If")
}

/// Only this EBNF-declared `and` join applies this policy. Period/then joins do
/// not call it, and nested abilities/branches are never traversed for a match.
pub(crate) fn sequence(head: &Value, tail: &Value) -> Result<Value, String> {
    let head = instructions(head)?;
    let tail = instructions(tail)?;
    if head
        .len()
        .checked_add(tail.len())
        .is_none_or(|length| length > 16_384)
    {
        return Err("instruction-list semantic work bound".into());
    }
    if forbidden_join(head, tail) {
        return Err("and does not end an optional action or a condition early".into());
    }
    Ok(Value::Array(head.iter().chain(tail).cloned().collect()))
}

pub(crate) fn join(name: &str, head: &Value, tail: &Value) -> Result<Value, String> {
    match name {
        "and_sequence" => sequence(head, tail),
        "then_sequence" | "optional_then" => then_sequence(head, tail, name == "optional_then"),
        _ => Err(format!("unknown action join {name}")),
    }
}

// These joins also participate in inverse partition search. Keep both
// directions within the same finite action and serialized-byte budget.
const THEN_ACTIONS: usize = 64;
const THEN_BYTES: usize = 256 * 1024;

/// Fast upper bound on serialized JSON byte length; avoids allocating a JSON
/// buffer unless the value might actually exceed `limit`.
pub(crate) fn json_size_upper_bound(value: &Value, limit: usize) -> usize {
    fn walk(value: &Value, acc: &mut usize, limit: usize) {
        if *acc > limit {
            return;
        }
        match value {
            Value::Null => *acc += 4,
            Value::Bool(_) => *acc += 5,
            Value::Number(_) => *acc += 24,
            Value::String(s) => *acc += s.len().saturating_mul(6).saturating_add(2),
            Value::Array(items) => {
                *acc += 2 + items.len();
                for item in items {
                    walk(item, acc, limit);
                    if *acc > limit {
                        return;
                    }
                }
            }
            Value::Object(map) => {
                *acc += 2 + map.len().saturating_mul(2);
                for (k, v) in map {
                    *acc += k.len().saturating_mul(6).saturating_add(2);
                    walk(v, acc, limit);
                    if *acc > limit {
                        return;
                    }
                }
            }
        }
    }
    let mut acc = 0;
    walk(value, &mut acc, limit);
    acc
}

fn then_parts<'a, S: SemanticValues>(
    values: &'a S,
    value: &'a S::Item,
) -> Result<&'a [S::Item], S::Error> {
    let items = values
        .items(value)
        .ok_or_else(|| S::refused("expected instruction list"))?;
    if items.is_empty() || items.len() > THEN_ACTIONS || !values.fits_bytes(value, THEN_BYTES) {
        return Err(S::refused("then composition work bound"));
    }
    Ok(items)
}

fn then_allowed<S: SemanticValues>(
    values: &S,
    head: &[S::Item],
    tail: &[S::Item],
    inside: bool,
) -> bool {
    let tag = |item| values.field(item, "kind").and_then(|kind| values.str(kind));
    let new_choice = tail.first().and_then(tag) == Some("Optional");
    // A condition governs to the full stop.
    if head.last().and_then(tag) == Some("If") {
        return false;
    }
    if inside {
        !new_choice
    } else {
        head.last().and_then(tag) != Some("Optional") || new_choice
    }
}

pub(crate) fn then_sequence_values<S: SemanticValues>(
    values: &mut S,
    head: &S::Item,
    tail: &S::Item,
    inside: bool,
) -> Result<S::Item, S::Error> {
    let left = then_parts(values, head)?;
    let right = then_parts(values, tail)?;
    if left.len() + right.len() > THEN_ACTIONS || !then_allowed(values, left, right, inside) {
        return Err(S::refused(
            "then keeps one optional action but starts an explicit new choice",
        ));
    }
    let joined: smallvec::SmallVec<[S::Item; 8]> = left.iter().chain(right).cloned().collect();
    let joined = values.list(joined)?;
    then_parts(values, &joined)?;
    Ok(joined)
}

pub(crate) fn then_sequence(head: &Value, tail: &Value, inside: bool) -> Result<Value, String> {
    then_sequence_values(&mut OwnedValues, head, tail, inside)
}

type SplitBounds<'a> = (
    usize,
    usize,
    Option<&'a crate::list_shapes::ListShape>,
    Option<&'a crate::list_shapes::ListShape>,
);

fn split_bounds<'a>(
    head: &Pattern,
    tail: &Pattern,
    len: usize,
    min_each: usize,
    ctx: Option<UnifyCtx<'a>>,
) -> Option<SplitBounds<'a>> {
    let head_shape = match head {
        Pattern::Hole(name, _) => ctx.and_then(|c| c.hole(name)),
        _ => None,
    };
    let tail_shape = match tail {
        Pattern::Hole(name, _) => ctx.and_then(|c| c.hole(name)),
        _ => None,
    };
    let hmin = head_shape.map_or(0, |s| s.min_len()).max(min_each);
    let hmax = head_shape.and_then(|s| s.max_len());
    let tmin = tail_shape.map_or(0, |s| s.min_len()).max(min_each);
    let tmax = tail_shape.and_then(|s| s.max_len());
    let lo = hmin.max(tmax.map_or(0, |m| len.saturating_sub(m)));
    let hi = hmax
        .map_or(len, |m| m.min(len))
        .min(len.saturating_sub(tmin));
    (lo <= hi).then_some((lo, hi, head_shape, tail_shape))
}

fn unify_pair<'p, 'v>(
    head: &'p Pattern,
    tail: &'p Pattern,
    left: Value,
    right: Value,
    bindings: &Bindings<'p, 'v>,
    result: &mut Vec<Bindings<'p, 'v>>,
) {
    if let (Pattern::Hole(h, _), Pattern::Hole(t, _)) = (head, tail) {
        if let Some(bound) = bind(h, Cow::Owned(left), bindings.clone())
            && let Some(done) = bind(t, Cow::Owned(right), bound)
        {
            result.push(done);
        }
        return;
    }
    for bound in head.unify_made(&left, bindings) {
        result.extend(tail.unify_made(&right, &bound));
    }
}

fn unify_then<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
    inside: bool,
    ctx: Option<UnifyCtx<'p>>,
) -> Vec<Bindings<'p, 'v>> {
    let [head, tail] = args else {
        return Vec::new();
    };
    let Ok(items) = then_parts(&OwnedValues, value) else {
        return Vec::new();
    };
    let Some((lo, hi, head_shape, tail_shape)) = split_bounds(head, tail, items.len(), 1, ctx)
    else {
        return Vec::new();
    };
    let tags = ctx.map(|c| c.tags.slice_tags(items));
    let mut result = Vec::new();
    for split in lo..=hi {
        if !then_allowed(&OwnedValues, &items[..split], &items[split..], inside) {
            continue;
        }
        if let Some(t) = tags.as_deref()
            && (head_shape.is_some_and(|s| !s.matches_tags(&t[..split]))
                || tail_shape.is_some_and(|s| !s.matches_tags(&t[split..])))
        {
            continue;
        }
        let left = Value::Array(items[..split].to_vec());
        let right = Value::Array(items[split..].to_vec());
        unify_pair(head, tail, left, right, &bindings, &mut result);
    }
    result
}

/// A choice of one card from your hand put onto the battlefield.
fn hand_entry(items: &[Value]) -> bool {
    let [choose, put] = items else { return false };
    let chosen = &choose["args"]["operation"];
    let mut moved = &put["args"]["operation"];
    if moved["$sym"] == "choice_move_result" {
        moved = &moved["args"][0];
    }
    chosen["kind"] == "ChooseObjects"
        && chosen["args"]["objects"]["args"]["scope"]
            == node!({"Players":{"zone":"Hand","players":controller()}})
        && moved["kind"] == "Move"
        && moved["args"]["destination"].get("Battlefield").is_some()
}

/// `You may put a creature card from your hand onto the battlefield. If you do, ...`
/// pays with the card itself (`payment_put_hand_card`), so an offered action never
/// performs that put as a competing reading.
pub(crate) fn offered_action(actions: &Value) -> Result<Value, String> {
    if hand_entry(instructions(actions)?) {
        return Err("a put from the hand pays with the card itself".into());
    }
    Ok(actions.clone())
}

/// A bare move of the revealed top card uses the clause that supplies that card.
pub(crate) fn independent_top_continuation(actions: &Value) -> Result<Value, String> {
    let [effect] = instructions(actions)? else {
        return Ok(actions.clone());
    };
    let operation = &effect["args"]["operation"];
    let args = &operation["args"];
    let objects = &args["objects"];
    let one = &objects["args"][0];
    let reference = &one["args"];
    let pronoun = &reference["args"][0];
    let destination = &args["destination"];
    if effect["kind"] == "Effect"
        && operation["kind"] == "Move"
        && args["qualifiers"] == node!([])
        && (destination.get("OwnersGraveyard").is_some()
            || destination["Library"]["position"] == "Bottom")
        && objects["$sym"] == "exile_followup"
        && one["kind"] == "One"
        && reference["$sym"] == "member_count_it"
        && pronoun["$sym"] == "it"
        && pronoun["args"] == node!([])
    {
        return Err("the moved card is the revealed top card".into());
    }
    Ok(actions.clone())
}

/// This compound producer has its own declared completion receipt. It cannot
/// use the generic single-action backwards reference as a competing reading.
pub(crate) fn single_base(actions: &Value) -> Result<Value, String> {
    if compound(instructions(actions)?) {
        return Err("compound discard-hand/draw uses its declared completion receipt".into());
    }
    Ok(actions.clone())
}

pub(crate) fn action_guard(name: &str, actions: &Value) -> Result<Value, String> {
    match name {
        "single_reflexive_base" => single_base(actions),
        "offered_action" => offered_action(actions),
        "independent_top_continuation" => independent_top_continuation(actions),
        _ => Err(format!("unknown action guard {name}")),
    }
}

/// A second explicit choice is outside the preceding `you may have` offer.
/// Groups are transparent; choices inside conditions or future abilities keep
/// their own scope. This guard never relocates instructions or changes operands.
pub(crate) fn program(value: &Value) -> Result<Value, String> {
    checked_program(value, Offer::SingleChoice)
}

/// Generic `you may` recipes cannot turn an explicit sacrifice payment into
/// an optional program around a required payment. Its owning payment clause
/// already sets optionality and supplies the dependent success condition.
/// Conditions and future abilities retain their own independent scopes.
pub(crate) fn action_program(value: &Value) -> Result<Value, String> {
    checked_program(value, Offer::Action)
}

#[derive(Clone, Copy)]
enum Offer {
    SingleChoice,
    Action,
}

fn required_sacrifice(item: &Value) -> bool {
    let operation = &item["args"]["operation"];
    item["kind"] == "Effect"
        && operation["kind"] == "PayCost"
        && operation["args"]["optional"] == false
        && operation["args"]["cost"]["parts"]
            .as_array()
            .is_some_and(|parts| parts.iter().any(|part| part.get("Sacrifice").is_some()))
}

/// `Pay {1}. If you do, ...` checked by its own success: under a generic `you may`
/// it is the optional payment its `you may pay` clause already reads.
fn checked_payment(items: &[Value]) -> bool {
    items.windows(2).any(|pair| {
        let operation = &pair[0]["args"]["operation"];
        let condition = &pair[1]["args"]["condition"];
        pair[0]["kind"] == "Effect"
            && operation["kind"] == "PayCost"
            && operation["args"]["optional"] == false
            && pair[1]["kind"] == "If"
            && condition["kind"] == "PaymentChosen"
            && (condition["args"] == pair[0]["args"]["result"]
                // While parsing, the check still names the payment as the last result.
                || condition["args"]["$sym"] == "last_result")
    })
}

/// `X unless that player pays`: the payer decides first, so `you may X unless that player
/// pays` offers X after the payment is declined, never the payment and X together.
fn bought_off(items: &[Value]) -> bool {
    items.windows(2).any(|pair| {
        let operation = &pair[0]["args"]["operation"];
        let condition = &pair[1]["args"]["condition"];
        operation["kind"] == "PayCost"
            && operation["args"]["optional"] == true
            && operation["args"]["player"]["kind"] != "AbilityController"
            && condition["kind"] == "Not"
            && condition["args"]["kind"] == "PaymentChosen"
    })
}

// A history count and a fronted duration establish separate instructions.
// Only the marked second action can satisfy either of these direct shapes.
fn independent_followup(items: &[Value]) -> bool {
    let [first, second] = items else { return false };
    let initial = &first["args"]["operation"];
    let marked = &second["args"]["operation"];
    let next = &marked["args"][0];
    if first["kind"] != "Effect"
        || second["kind"] != "Effect"
        || marked["$sym"] != "independent_sentence"
    {
        return false;
    }
    if next["kind"] == "PutCounters" {
        return initial["kind"] == "Discard" && initial["args"]["players"] == controller();
    }
    let args = &next["args"];
    let mut objects = &args["affected"]["Objects"];
    if objects["$sym"] == "distributive_pump_subject" {
        objects = &objects["args"][0];
    }
    let zone = &objects["args"];
    let filter = &zone["filter"];
    initial["kind"] == "PutCounters"
        && next["kind"] == "CreateContinuousEffect"
        && args["duration"] == "EndOfTurn"
        && args["evaluation"] == "Snapshot"
        && args["changes"].as_array().is_some_and(
            |changes| matches!(changes.as_slice(), [change] if super::sets_both_base_stats(change)),
        )
        && objects["kind"] == "Zone"
        && zone["scope"]["Shared"] == "Battlefield"
        && filter["kind"] == "AllOf"
        && filter["args"]
            .as_array()
            .is_some_and(|parts| parts.contains(&node!({"kind":"Modified"})))
}

/// A bare optional prefix cannot absorb the later card-selection sentence.
/// Explicit success clauses and one-sentence look/then-select grammar own that
/// scope. Groups remain transparent; nested conditional programs remain local.
fn check_sequence(items: &[Value], offer: Offer) -> Result<(), String> {
    // In "you may [action] at [time]" the later trigger offers the action.
    // A separate immediate action can still be offered with a delayed follow-up.
    if matches!(offer, Offer::Action)
        && let [only] = items
        && only["kind"] == "Effect"
        && only["args"]["operation"]["kind"] == "CreateDelayedTrigger"
    {
        return Err("the delayed action owns the optional choice".into());
    }
    if matches!(offer, Offer::Action)
        && items.split_first().is_some_and(|(head, tail)| {
            untap_and_remove_from_combat(std::slice::from_ref(head), tail)
        })
    {
        return Err("optional untap and combat removal use their single-clause form".into());
    }
    let look_selection = items.windows(2).any(|pair| {
        let mut operation = &pair[0]["args"]["operation"];
        if operation["$sym"] == "look_inline" {
            operation = &operation["args"][0];
        }
        pair[0]["kind"] == "Effect"
            && operation["kind"] == "LookAt"
            && pair[1]["kind"] == "Effect"
            && pair[1]["args"]["operation"]["kind"] == "ChooseObjects"
    });
    if look_selection {
        return Err("optional look/selection uses an explicit shared-scope clause".into());
    }
    if matches!(offer, Offer::Action) && independent_followup(items) {
        return Err("the following sentence has its own scope".into());
    }
    if matches!(offer, Offer::Action) && checked_payment(items) {
        return Err("an optional payment uses its declared payment clause".into());
    }
    Ok(())
}

fn checked_program(value: &Value, offer: Offer) -> Result<Value, String> {
    crate::functions::branch_bounds(value)?;
    let items = value["instructions"]
        .as_array()
        .ok_or("optional program needs instructions")?;
    check_sequence(items, offer)?;
    if matches!(offer, Offer::Action) && bought_off(items) {
        return Err("another player's payment comes before the offer".into());
    }
    let mut pending: Vec<_> = items.iter().collect();
    let mut work = 0usize;
    while let Some(item) = pending.pop() {
        work += 1;
        if work > 16_384 {
            return Err("optional program instruction limit".into());
        }
        match offer {
            Offer::SingleChoice if item["kind"] == "Optional" => {
                return Err(
                    "an explicit new choice is outside the preceding optional offer".into(),
                );
            }
            Offer::Action if required_sacrifice(item) => {
                return Err("an optional sacrifice uses its declared payment clause".into());
            }
            _ => {}
        }
        if item["kind"] == "Group" {
            let group = item["args"]["instructions"]
                .as_array()
                .ok_or("optional program group needs instructions")?;
            check_sequence(group, offer)?;
            pending.extend(group);
        }
    }
    Ok(value.clone())
}

pub(crate) fn unify<'p, 'v>(
    name: &str,
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
    ctx: Option<UnifyCtx<'p>>,
) -> Vec<Bindings<'p, 'v>> {
    match name {
        "and_sequence" => unify_sequence(args, value, bindings, ctx),
        "then_sequence" => unify_then(args, value, bindings, false, ctx),
        "optional_then" => unify_then(args, value, bindings, true, ctx),
        "single_reflexive_base" => unify_base(args, value, bindings, ctx),
        "offered_action" | "independent_top_continuation" => match args {
            [inner] if action_guard(name, value).is_ok() => inner.unify_with(value, bindings, ctx),
            _ => Vec::new(),
        },
        "may_command_program" => match args {
            [inner] if may_command_program(value).is_ok() => inner.unify_with(value, bindings, ctx),
            _ => Vec::new(),
        },
        "optional_action_program" => match args {
            [inner] if action_program(value).is_ok() => inner.unify_with(value, bindings, ctx),
            _ => Vec::new(),
        },
        "optional_program" => match args {
            [inner] if program(value).is_ok() => inner.unify_with(value, bindings, ctx),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

pub(crate) fn unify_base<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
    ctx: Option<UnifyCtx<'p>>,
) -> Vec<Bindings<'p, 'v>> {
    let [inner] = args else { return Vec::new() };
    if single_base(value).is_err() {
        return Vec::new();
    }
    inner.unify_with(value, bindings, ctx)
}

pub(crate) fn unify_sequence<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
    ctx: Option<UnifyCtx<'p>>,
) -> Vec<Bindings<'p, 'v>> {
    let [head, tail] = args else {
        return Vec::new();
    };
    let Ok(items) = instructions(value) else {
        return Vec::new();
    };
    let Some((lo, hi, head_shape, tail_shape)) = split_bounds(head, tail, items.len(), 0, ctx)
    else {
        return Vec::new();
    };
    let tags = ctx.map(|c| c.tags.slice_tags(items));
    let mut result = Vec::new();
    // Same contiguous partitions as the former pair of instruction splices.
    for split in lo..=hi {
        if forbidden_join(&items[..split], &items[split..]) {
            continue;
        }
        if let Some(t) = tags.as_deref()
            && (head_shape.is_some_and(|s| !s.matches_tags(&t[..split]))
                || tail_shape.is_some_and(|s| !s.matches_tags(&t[split..])))
        {
            continue;
        }
        let left = Value::Array(items[..split].to_vec());
        let right = Value::Array(items[split..].to_vec());
        unify_pair(head, tail, left, right, &bindings, &mut result);
    }
    result
}

/// Indicative “it connives” is not a command following “you may”.
/// A separate typed “have it connive” production owns that surface.
pub(crate) fn may_command_program(value: &Value) -> Result<Value, String> {
    let items = value["instructions"].as_array().ok_or("expected program")?;
    if let [only] = items.as_slice() {
        let operation = &only["args"]["operation"];
        if only["kind"] == "Effect"
            && operation["kind"] == "Keyword"
            && operation["args"]["action"].get("Connive").is_some()
        {
            return Err("an indicative connive clause is not a may-command".into());
        }
    }
    Ok(value.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ir_schema::Ty;

    #[test]
    fn generic_optional_actions_do_not_absorb_required_sacrifice_payments() {
        let payment = node!({"kind":"Effect","args":{"operation":{
            "kind":"PayCost","args":{"optional":false,"cost":{"parts":[{"Sacrifice":{}}]}}
        }}});
        let direct = node!({"instructions":[payment.clone()]});
        assert!(action_program(&direct).is_err());
        assert!(program(&direct).is_ok()); // The earlier policy is unchanged.
        let grouped = node!({"instructions":[{"kind":"Group","args":direct}]});
        assert!(action_program(&grouped).is_err());
        let nested = node!({"instructions":[{"kind":"If","args":{
            "then":{"instructions":[payment]},"otherwise":{"instructions":[]}
        }}]});
        assert_eq!(action_program(&nested).unwrap(), nested);
        let independent = node!({"instructions":[{"kind":"Optional"}]});
        assert_eq!(action_program(&independent).unwrap(), independent);
        let args = [Pattern::Hole("body".into(), Ty::Named("Program".into()))];
        assert!(
            unify(
                "optional_action_program",
                &args,
                &grouped,
                Bindings::new(),
                None
            )
            .is_empty()
        );
        assert_eq!(
            unify(
                "optional_action_program",
                &args,
                &nested,
                Bindings::new(),
                None
            )
            .len(),
            1
        );
    }

    #[test]
    fn an_offered_action_never_performs_a_put_from_the_hand() {
        let choose = |zone: &str| {
            node!({"kind":"Effect","args":{"operation":{"kind":"ChooseObjects","args":{
                "objects":{"kind":"Zone","args":{"scope":{"Players":{"zone":zone,"players":controller()}}}}
            }}}})
        };
        let put = node!({"kind":"Effect","args":{"operation":{"kind":"Move","args":{
            "destination":{"Battlefield":{}}
        }}}});
        let hand = node!([choose("Hand"), put.clone()]);
        assert!(offered_action(&hand).is_err());
        let mut marked = hand.clone();
        marked[1]["args"]["operation"] = node!({"$sym":"choice_move_result",
            "args":[put["args"]["operation"]],"at":0});
        assert!(offered_action(&marked).is_err());
        let args = [Pattern::Hole(
            "body".into(),
            Ty::Vec(Box::new(Ty::Named("Instruction".into()))),
        )];
        assert!(unify("offered_action", &args, &hand, Bindings::new(), None).is_empty());
        let graveyard = node!([choose("Graveyard"), put]);
        assert_eq!(offered_action(&graveyard).unwrap(), graveyard);
        assert_eq!(
            unify("offered_action", &args, &graveyard, Bindings::new(), None).len(),
            1
        );
    }

    #[test]
    fn generic_optional_actions_do_not_absorb_a_payment_checked_by_its_success() {
        let pay = |optional: bool| {
            node!({"kind":"Effect","args":{"result":0,"operation":{
                "kind":"PayCost","args":{"optional":optional,"cost":{"parts":[{"Mana":[]}]}}
            }}})
        };
        let check = node!({"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0}}});
        let reflexive =
            node!({"kind":"Effect","args":{"result":1,"operation":{"kind":"ReflexiveTrigger"}}});
        let checked = node!({"instructions":[pay(false), check.clone()]});
        assert!(action_program(&checked).is_err());
        assert!(program(&checked).is_ok());
        let grouped = node!({"instructions":[{"kind":"Group","args":checked}]});
        assert!(action_program(&grouped).is_err());
        // `You may pay {1}. When you do, ...` keeps its required payment.
        let when = node!({"instructions":[pay(false), reflexive]});
        assert!(action_program(&when).is_ok());
        let offered = node!({"instructions":[pay(true), check]});
        assert!(action_program(&offered).is_ok());
    }

    #[test]
    fn optional_offer_excludes_a_new_choice_but_keeps_conditional_choices() {
        let extra = node!({"kind":"Optional","args":{"body":{"instructions":[]}}});
        let bad = node!({"instructions":[{"kind":"Effect"},extra.clone()]});
        assert!(program(&bad).is_err());
        let grouped = node!({"instructions":[{"kind":"Group","args":bad}]});
        assert!(program(&grouped).is_err());
        let allowed = node!({"instructions":[{"kind":"If","args":{
            "then":{"instructions":[extra]},"otherwise":{"instructions":[]}
        }}]});
        assert_eq!(program(&allowed).unwrap(), allowed);
        let args = [Pattern::Hole("body".into(), Ty::Named("Program".into()))];
        assert!(unify("optional_program", &args, &grouped, Bindings::new(), None).is_empty());
        assert_eq!(
            unify("optional_program", &args, &allowed, Bindings::new(), None).len(),
            1
        );
    }

    #[test]
    fn phrase_gaps_compose_complete_native_cards_without_the_absorbed_choice() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../../tests/fixtures/shared-clauses-21.json"))
                .unwrap();
        let engine = crate::test_support::engine();
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let attempt = engine.inspect_with_candidate_ir(name, case["text"].as_str().unwrap());
            assert!(attempt.result.is_ok(), "{name}: {:?}", attempt.evidence);
            let actual = attempt.result.unwrap();
            assert!(
                actual
                    .readings
                    .contains(&crate::engine::canonical_abilities(&case["expected"]).unwrap()),
                "{name}"
            );
            eprintln!("{name}: {} complete readings", actual.readings.len());
        }
    }

    #[test]
    fn then_continues_an_option_but_another_option_starts_a_new_choice() {
        let plain = node!([{"kind":"Effect"}]);
        let option = node!([{"kind":"Optional"}]);
        assert!(then_sequence(&option, &plain, false).is_err());
        assert!(then_sequence(&option, &option, false).is_ok());
        assert!(then_sequence(&plain, &option, true).is_err());
        assert!(then_sequence(&plain, &plain, true).is_ok());
        let too_many = Value::Array(vec![node!({"kind":"Effect"}); THEN_ACTIONS + 1]);
        assert!(then_sequence(&too_many, &plain, true).is_err());
    }

    #[test]
    fn then_forward_and_inverse_obey_the_same_partition_guards() {
        let args = [
            Pattern::Hole("head".into(), Ty::Opaque),
            Pattern::Hole("tail".into(), Ty::Opaque),
        ];
        let plain = node!([{"kind":"Effect"}]);
        let option = node!([{"kind":"Optional"}]);
        for (head, tail, inside, permitted) in [
            (&plain, &plain, false, true),
            (&plain, &plain, true, true),
            (&option, &plain, false, false),
            (&option, &option, false, true),
            (&plain, &option, true, false),
        ] {
            let value = node!([head[0].clone(), tail[0].clone()]);
            let inverse = unify_then(&args, &value, Bindings::new(), inside, None);
            assert_eq!(then_sequence(head, tail, inside).is_ok(), permitted);
            assert_eq!(!inverse.is_empty(), permitted);
        }
        assert!(then_sequence(&node!([]), &plain, false).is_err());
        assert!(unify_then(&args, &plain, Bindings::new(), false, None).is_empty());
    }
    fn discard() -> Value {
        node!({"kind":"Effect","args":{"result":{"$sym":"next","args":[],"at":0},"operation":{"kind":"Discard","args":{
            "players":controller(),"random":false,"amount":{"kind":"CountObjects","args":{"kind":"Zone","args":{
                "scope":{"Players":{"zone":"Hand","players":controller()}},"kind":"Card","filter":{"kind":"Any"}
            }}}
        }}}})
    }
    fn draw() -> Value {
        node!({"kind":"Effect","args":{"result":1,"operation":{"kind":"Draw","args":{"players":controller(),"amount":{"kind":"Constant","args":2}}}}})
    }
    fn option() -> Value {
        node!({"kind":"Optional","args":{"decider":{"kind":"AbilityController"},"body":{"instructions":[discard()]}}})
    }
    #[test]
    fn only_declared_same_player_hand_draw_split_is_rejected() {
        assert!(sequence(&node!([option()]), &node!([draw()])).is_err());
        assert!(sequence(&node!([discard()]), &node!([draw()])).is_ok());
        let mut other = draw();
        other["args"]["operation"]["args"]["players"] =
            node!({"kind":"OpponentsOf","args":{"kind":"AbilityController"}});
        assert!(sequence(&node!([option()]), &node!([other])).is_ok());
        let mut one = option();
        one["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["amount"] =
            node!({"kind":"Constant","args":1});
        assert!(sequence(&node!([one]), &node!([draw()])).is_ok());
        let scope = node!({"$sym":"scope","args":[option()]});
        assert!(sequence(&node!([scope]), &node!([draw()])).is_ok());
    }
    #[test]
    fn compound_base_guard_has_the_same_forward_and_inverse_contract() {
        let actions = node!([discard(), draw()]);
        let hole = [Pattern::Hole("body".into(), Ty::Opaque)];
        assert!(single_base(&actions).is_err());
        assert!(unify_base(&hole, &actions, Bindings::new(), None).is_empty());
        for allowed in [
            node!([discard()]),
            node!([draw()]),
            node!([draw(), discard()]),
            node!([{"$sym":"holder","args":[actions.clone()]}]),
        ] {
            assert_eq!(single_base(&allowed).unwrap(), allowed);
            assert_eq!(unify_base(&hole, &allowed, Bindings::new(), None).len(), 1);
        }
    }
    #[test]
    fn inverse_partitions_never_reintroduce_the_forbidden_join() {
        let value = node!([option(), draw()]);
        let args = [
            Pattern::Hole("head".into(), Ty::Opaque),
            Pattern::Hole("tail".into(), Ty::Opaque),
        ];
        let bindings = unify_sequence(&args, &value, Bindings::new(), None);
        assert_eq!(bindings.len(), 2);
        for binding in bindings {
            assert_eq!(
                sequence(binding.get("head").unwrap(), binding.get("tail").unwrap()).unwrap(),
                value
            );
        }
    }
    #[test]
    fn may_command_rejects_only_direct_indicative_connive() {
        let connive = node!({"instructions":[{"kind":"Effect","args":{"operation":{
            "kind":"Keyword","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},
                "action":{"Connive":{"object":{"kind":"Source"},"amount":null}}}
        }}}]});
        let draw = node!({"instructions":[{"kind":"Effect","args":{"operation":{
            "kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}
        }}}]});
        assert!(may_command_program(&connive).is_err());
        assert!(may_command_program(&draw).is_ok());
    }
}
