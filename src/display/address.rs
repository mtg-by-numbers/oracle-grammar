//! Prove a parsed address still identifies the intended bound operand.
//! Record fields retain their identity; canonical list ordering may not.
use super::path::{WireStep, wrapped_operand};
use crate::engine::spell_paragraphs::ordinary_instructions;
use crate::model::value::Value;
use smallvec::SmallVec;

pub(super) fn child<'a>(value: &'a Value, step: &WireStep) -> Option<&'a Value> {
    match step {
        WireStep::Field(field) => value.get(field),
        WireStep::Index(index) => value.get(*index),
    }
}

pub(super) fn at<'a>(value: &'a Value, path: &[WireStep]) -> Option<&'a Value> {
    path.iter().try_fold(value, child)
}

/// The binder moves a target specification to its announcement and leaves the
/// assigned slot at the original use. Follow that slot in its owning scope.
pub(super) fn target_move<'a>(
    raw: &'a Value,
    bound: &Value,
    wire: &[WireStep],
) -> Option<(&'a Value, Vec<WireStep>)> {
    let mut value = raw;
    let mut owner = None;
    for (depth, step) in wire.iter().enumerate() {
        if value.get("announcement").is_some() {
            owner = Some(depth);
        }
        if value["$sym"] == "target"
            && let [WireStep::Field(field), WireStep::Index(0), tail @ ..] = &wire[depth..]
            && field == "args"
        {
            let spec = &value["args"][0];
            let assigned = bound_target_slot(raw, bound, &wire[..depth])
                .or_else(|| bound_target_spec(raw, bound, &wire[..owner?], spec))?;
            let (source, suffix) = bound_path(spec, at(bound, &assigned)?, tail)?;
            let mut path = assigned;
            path.extend(suffix);
            return Some((source, path));
        }
        value = child(value, step)?;
    }
    None
}

fn target_path(mut owner: Vec<WireStep>, index: usize) -> Vec<WireStep> {
    owner.extend([
        WireStep::Field("announcement".into()),
        WireStep::Field("targets".into()),
        WireStep::Index(index),
    ]);
    owner
}

fn bound_target_slot(raw: &Value, bound: &Value, lexical: &[WireStep]) -> Option<Vec<WireStep>> {
    let (_, assigned) = bound_path(raw, bound, lexical)?;
    let slot = at(bound, &assigned)?.as_u64()?;
    for end in (0..=assigned.len()).rev() {
        if let Some(targets) = at(bound, &assigned[..end])?["announcement"]["targets"].as_array()
            && let Some(index) = unique(targets, |target| target["slot"].as_u64() == Some(slot))
        {
            return Some(target_path(assigned[..end].to_vec(), index));
        }
    }
    None
}

fn bound_target_spec(
    raw: &Value,
    bound: &Value,
    owner: &[WireStep],
    spec: &Value,
) -> Option<Vec<WireStep>> {
    // An inserted receipt can move the lexical use. Compare the full target
    // specification in the same owning announcement, with one unique match.
    let (_, owner) = bound_path(raw, bound, owner)?;
    let targets = at(bound, &owner)?["announcement"]["targets"].as_array()?;
    let mut work = 8192;
    let index = unique(targets, |target| shape(spec, target, &mut work))?;
    (work > 0).then(|| target_path(owner, index))
}

pub(super) fn bound_path<'a>(
    raw: &'a Value,
    bound: &Value,
    wire: &[WireStep],
) -> Option<(&'a Value, Vec<WireStep>)> {
    let (path, value) = bound_prefix(raw, bound, wire);
    Some((value?, path))
}

/// Adjacent ordinary spell paragraphs share a resolution program after binding.
/// Match a complete source paragraph at a unique offset in that program.
pub(super) fn spell_move<'a>(
    raw: &'a Value,
    bound: &Value,
    wire: &[WireStep],
) -> Option<(&'a Value, Vec<WireStep>)> {
    let [WireStep::Index(index), tail @ ..] = wire else {
        return None;
    };
    let paragraph = unwrap_markers(raw.get(*index)?);
    let source = ordinary_instructions(paragraph)?;
    let tail = if paragraph["kind"] == "WithPresentation" {
        let [WireStep::Field(args), WireStep::Field(ability), tail @ ..] = tail else {
            return None;
        };
        if args != "args" || ability != "ability" {
            return None;
        }
        tail
    } else {
        tail
    };
    let [
        WireStep::Field(args),
        WireStep::Field(body),
        WireStep::Field(instructions),
        WireStep::Index(index),
        suffix @ ..,
    ] = tail
    else {
        return None;
    };
    if args != "args" || body != "body" || instructions != "instructions" || source.is_empty() {
        return None;
    }
    let mut work = 8192;
    let mut found = None;
    for (ability, value) in bound.as_array()?.iter().enumerate() {
        let Some(target) =
            ordinary_instructions(value).filter(|target| target.len() > source.len())
        else {
            continue;
        };
        for (start, window) in target.windows(source.len()).enumerate() {
            if source
                .iter()
                .zip(window)
                .all(|(a, b)| shape(a, b, &mut work))
            {
                if found.is_some() {
                    return None;
                }
                found = Some((ability, value, start, window));
            }
        }
    }
    let (ability, value, start, window) = found.filter(|_| work > 0)?;
    let (source, suffix) = bound_path(source.get(*index)?, window.get(*index)?, suffix)?;
    let mut path = vec![WireStep::Index(ability)];
    if value["kind"] == "WithPresentation" {
        path.extend([
            WireStep::Field("args".into()),
            WireStep::Field("ability".into()),
        ]);
    }
    path.extend([
        WireStep::Field("args".into()),
        WireStep::Field("body".into()),
        WireStep::Field("instructions".into()),
        WireStep::Index(start + index),
    ]);
    path.extend(suffix);
    Some((source, path))
}

/// The longest address that survives binding before an operand changes
/// shape. This keeps a relocated leaf under its immediate proved owner.
pub(super) fn bound_prefix<'a>(
    mut raw: &'a Value,
    mut bound: &Value,
    mut wire: &[WireStep],
) -> (Vec<WireStep>, Option<&'a Value>) {
    let mut path = Vec::with_capacity(wire.len());
    let mut entry = false;
    while let Some((step, tail)) = wire.split_first() {
        if let Some(inner) = wrapped_operand(raw)
            && let [WireStep::Field(field), WireStep::Index(0), remainder @ ..] = wire
            && field == "args"
        {
            if matches!(raw["$sym"].as_str(), Some("holder" | "reflexive")) {
                entry = false;
            }
            raw = inner;
            wire = remainder;
            continue;
        }
        match raw["kind"].as_str() {
            Some("Replacement") => entry = raw["args"]["active"] == "SourceEntering",
            Some(
                "Spell" | "Activated" | "Triggered" | "Static" | "GrantAbility" | "CreateTrigger"
                | "CreateReplacement",
            ) => entry = false,
            _ => {}
        }
        if raw["kind"] != "WithPresentation"
            && bound["kind"] == "WithPresentation"
            && same_constructor(raw, &bound["args"]["ability"])
        {
            bound = &bound["args"]["ability"];
            path.extend([
                WireStep::Field("args".into()),
                WireStep::Field("ability".into()),
            ]);
        }
        if let [
            WireStep::Field(args),
            WireStep::Index(index),
            remainder @ ..,
        ] = wire
            && args == "args"
            && let Some((child, target, suffix)) = introduced_fields(raw, bound, *index)
        {
            raw = child;
            bound = target;
            path.extend(suffix);
            wire = remainder;
            continue;
        }
        if let WireStep::Field(field) = step
            && raw.get(field).is_some()
            && bound.get(field).is_none()
            && let Some((index, event)) = joined_event(raw, bound)
        {
            path.extend([WireStep::Field("AnyOf".into()), WireStep::Index(index)]);
            bound = event;
        }
        if matches!(path.last(), Some(WireStep::Field(field)) if field == "instructions")
            && let Some((source, target, index, suffix)) = flattened_step(raw, bound, wire)
        {
            raw = source;
            bound = target;
            path.push(WireStep::Index(index));
            wire = suffix;
            continue;
        }
        let next = match step {
            WireStep::Field(field) => raw
                .get(field)
                .zip(bound.get(field))
                .map(|(r, b)| (r, b, step.clone())),
            WireStep::Index(index) => array_step(raw, bound, &path, *index, entry),
        };
        let Some((next_raw, next_bound, step)) = next else {
            return (path, None);
        };
        raw = next_raw;
        bound = next_bound;
        path.push(step);
        wire = tail;
    }
    (path, Some(raw))
}

fn group_entries(value: &Value) -> Option<&[Value]> {
    (value["kind"] == "Group")
        .then(|| value["args"]["instructions"].as_array().map(Vec::as_slice))?
}

fn flattened_step<'a, 'b, 'w>(
    source: &'a Value,
    target: &'b Value,
    mut wire: &'w [WireStep],
) -> Option<(&'a Value, &'b Value, usize, &'w [WireStep])> {
    let source = source.as_array()?;
    let target = target.as_array()?;
    let WireStep::Index(index) = wire.first()? else {
        return None;
    };
    if source.len() == target.len() && group_entries(source.get(*index)?).is_none() {
        return None;
    }
    let mut entries = source.as_slice();
    let written = loop {
        let [WireStep::Index(index), rest @ ..] = wire else {
            return None;
        };
        let instruction = entries.get(*index)?;
        let Some(inner) = group_entries(instruction) else {
            wire = rest;
            break instruction;
        };
        let [
            WireStep::Field(args),
            WireStep::Field(instructions),
            rest @ ..,
        ] = rest
        else {
            return None;
        };
        if args != "args" || instructions != "instructions" {
            return None;
        }
        entries = inner;
        wire = rest;
    };
    // Canonicalization only splices these groups. Confirm the complete
    // instruction sequence before following the position of this use.
    let mut stack = SmallVec::<[_; 4]>::new();
    stack.push(source.iter());
    let mut position = 0;
    let mut projected = None;
    let mut work = 4096usize;
    while let Some(sequence) = stack.last_mut() {
        work = work.checked_sub(1)?;
        if let Some(instruction) = sequence.next() {
            if let Some(inner) = group_entries(instruction) {
                stack.push(inner.iter());
            } else {
                let target = target.get(position)?;
                if !same_constructor(instruction, target) {
                    return None;
                }
                if std::ptr::eq(instruction, written) {
                    projected = Some((instruction, target, position, wire));
                }
                position += 1;
            }
        } else {
            stack.pop();
        }
    }
    (position == target.len()).then_some(projected)?
}

fn introduced_fields<'a, 'b>(
    raw: &'a Value,
    bound: &'b Value,
    index: usize,
) -> Option<(&'a Value, &'b Value, smallvec::SmallVec<[WireStep; 3]>)> {
    let symbol = raw["$sym"].as_str()?;
    let child = raw["args"].get(index)?;
    let args = &bound["args"];
    let (target, field, slot) = if symbol == "conditional_ability"
        && bound["kind"] == "Conditional"
        && args["otherwise"].as_array().is_some_and(Vec::is_empty)
    {
        match index {
            0 => (args.get("condition")?, "condition", None),
            1 => {
                let [ability] = args["then"].as_array()?.as_slice() else {
                    return None;
                };
                (ability, "then", Some(0))
            }
            _ => return None,
        }
    } else if index == 0
        && crate::functions::casting_branch(symbol)
        && bound["kind"] == "CostBranch"
        && args["keyword"]
            == crate::functions::Choice::of(symbol)
                .map_or("Overload", crate::functions::Choice::keyword)
    {
        (args.get("cost")?, "cost", None)
    } else {
        return None;
    };
    let mut path = smallvec::smallvec![
        WireStep::Field("args".into()),
        WireStep::Field(field.into())
    ];
    path.extend(slot.map(WireStep::Index));
    Some((child, target, path))
}

fn array_step<'a, 'b>(
    raw: &'a Value,
    bound: &'b Value,
    path: &[WireStep],
    index: usize,
    entry: bool,
) -> Option<(&'a Value, &'b Value, WireStep)> {
    let positions = raw.as_array()?;
    let canonical = bound.as_array()?;
    let item = positions.get(index)?;
    let ordered = matches!(path.last(), Some(WireStep::Field(field)) if matches!(field.as_str(), "options" | "abilities" | "instructions" | "chapters" | "levels"))
        || path.is_empty();
    let only_placement = positions.len() == 1
        && canonical.len() == 1
        && matches!(path.last(), Some(WireStep::Field(field)) if field == "placements");
    let target = if only_placement
        || ordered
            && positions.len() == canonical.len()
            && positions
                .iter()
                .zip(canonical)
                .all(|(a, b)| same_constructor(a, b))
    {
        // Modal and explicit ability order survive binding.
        index
    } else {
        index_of(positions, canonical, index, entry)
            .or_else(|| same_change(positions, canonical, item, path))
            .or_else(|| same_event(positions, canonical, item, path))
            .or_else(|| ordered.then(|| joined_trigger_index(item, canonical))?)
            .or_else(|| ordered.then(|| joined_static_index(item, canonical))?)?
    };
    Some((item, canonical.get(target)?, WireStep::Index(target)))
}

fn same_event(raw: &[Value], bound: &[Value], item: &Value, path: &[WireStep]) -> Option<usize> {
    if !matches!(path, [.., WireStep::Field(event), WireStep::Field(union)]
            if event == "event" && union == "AnyOf")
    {
        return None;
    }
    let kind = event_tag(item)?;
    unique(raw, |candidate| event_tag(candidate) == Some(kind))?;
    unique(bound, |candidate| event_tag(candidate) == Some(kind))
}

fn event_tag(value: &Value) -> Option<(&str, Option<&str>)> {
    let fields = value.as_object()?;
    let (name, body) = fields.iter().next()?;
    (fields.len() == 1).then(|| (name.as_str(), body["event"].as_str()))
}

pub(super) fn same_constructor(raw: &Value, bound: &Value) -> bool {
    let raw = unwrap_markers(raw);
    let bound = if raw["kind"] != "WithPresentation" && bound["kind"] == "WithPresentation" {
        &bound["args"]["ability"]
    } else {
        bound
    };
    match raw["$sym"].as_str() {
        Some("conditional_ability") => bound["kind"] == "Conditional",
        Some("gift_branch") => bound["kind"] == "Gift",
        Some(symbol) if crate::functions::casting_branch(symbol) => {
            bound["kind"] == "CostBranch"
                && bound["args"]["keyword"]
                    == crate::functions::Choice::of(symbol)
                        .map_or("Overload", crate::functions::Choice::keyword)
        }
        _ => raw.get("kind") == bound.get("kind"),
    }
}

fn same_change(raw: &[Value], bound: &[Value], item: &Value, path: &[WireStep]) -> Option<usize> {
    if raw.len() != bound.len()
        || !matches!(path.last(), Some(WireStep::Field(field)) if field == "changes")
    {
        return None;
    }
    // Binding can insert receipts or presentation in a granted ability.
    // A unique change of this constructor still owns that same nested frame.
    let kind = unwrap_markers(item)["kind"].as_str()?;
    unique(raw, |value| unwrap_markers(value)["kind"] == kind)?;
    unique(bound, |value| value["kind"] == kind)
}

fn joined_event<'b>(raw: &Value, bound: &'b Value) -> Option<(usize, &'b Value)> {
    if raw.get("AnyOf").is_some() || !raw.is_object() {
        return None;
    }
    let events = bound.get("AnyOf")?.as_array()?;
    let mut work = 8192;
    let index = unique(events, |event| shape(raw, event, &mut work)).or_else(|| {
        let tag = event_tag(raw)?;
        unique(events, |event| event_tag(event) == Some(tag))
    })?;
    (work > 0).then(|| (index, &events[index]))
}

fn joined_trigger_index(item: &Value, bound: &[Value]) -> Option<usize> {
    let item = unwrap_markers(item);
    if item["kind"] != "Triggered" {
        return None;
    }
    let mut work = 8192;
    let index = unique(bound, |candidate| {
        candidate["kind"] == "Triggered"
            && contains_events(&item["args"]["event"], &candidate["args"]["event"])
            && ["limits", "body", "announcement", "intervening_if"]
                .iter()
                .all(|field| shape(&item["args"][*field], &candidate["args"][*field], &mut work))
    })?;
    (work > 0).then_some(index)
}

fn contains_events(raw: &Value, bound: &Value) -> bool {
    let Some(source) = raw["AnyOf"].as_array() else {
        return joined_event(raw, bound).is_some();
    };
    let Some(target) = bound["AnyOf"].as_array() else {
        return false;
    };
    let mut seen = rustc_hash::FxHashSet::default();
    !source.is_empty()
        && source.len() <= target.len()
        && source
            .iter()
            .all(|event| joined_event(event, bound).is_some_and(|(index, _)| seen.insert(index)))
}

fn joined_static_index(item: &Value, bound: &[Value]) -> Option<usize> {
    let item = unwrap_markers(item);
    let args = &item["args"];
    let changes = args["changes"].as_array()?;
    if item["kind"] != "Static" || changes.is_empty() {
        return None;
    }
    let mut work = 8192;
    let index = unique(bound, |candidate| {
        let target = &candidate["args"];
        candidate["kind"] == "Static"
            && (args["kind"] == target["kind"]
                || item["$stat_definition"] == true
                    && target["kind"].get("CharacteristicDefining").is_some())
            && shape(&args["affected"], &target["affected"], &mut work)
            && target["changes"].as_array().is_some_and(|joined| {
                // Canonicalization appends adjacent statics' changes in order.
                // The owning static must be unique, but identical modifiers can
                // occur more than once under its shared selector. Addresses
                // inside changes still have to prove their own list index.
                if changes.len() < joined.len() {
                    return joined.windows(changes.len()).any(|window| {
                        changes.iter().zip(window).all(|(change, other)| {
                            shape(change, other, &mut work)
                                || joined_stats(change, other, &mut work)
                        })
                    });
                }
                changes.iter().any(|change| {
                    joined
                        .iter()
                        .any(|other| joined_stats(change, other, &mut work))
                }) && changes.iter().all(|change| {
                    unique(joined, |candidate| {
                        shape(change, candidate, &mut work)
                            || joined_stats(change, candidate, &mut work)
                    })
                    .is_some()
                })
            })
    })?;
    (work > 0).then_some(index)
}

fn joined_stats(raw: &Value, bound: &Value, work: &mut usize) -> bool {
    if raw["kind"] != "SetBasePowerToughness"
        || !crate::functions::sets_both_base_stats(bound)
        || crate::functions::sets_both_base_stats(raw)
    {
        return false;
    }
    ["power", "toughness"].into_iter().any(|field| {
        let source = &raw["args"][field];
        !source.is_null() && shape(source, &bound["args"][field], work)
    })
}

/// Only a proved lexical self-reference without a new holder can use the
/// top-level name when the binder has eliminated its independent AST leaf.
pub(super) fn in_face_holder(raw: &Value, wire: &[WireStep]) -> bool {
    let mut at = raw;
    for step in wire {
        if at["$sym"] == "holder" {
            return false;
        }
        let Some(child) = child(at, step) else {
            return false;
        };
        at = child;
    }
    at["$sym"] == "named_source" || at["kind"] == "Source"
}

fn index_of(raw: &[Value], bound: &[Value], index: usize, entry: bool) -> Option<usize> {
    if raw == bound {
        return Some(index);
    }
    let item = raw.get(index)?;
    if let Some(exact) = unique(bound, |candidate| unwrap_markers(item) == candidate) {
        // A single destination is not enough if several original operands
        // with different spans could have produced it after deduplication.
        if unique(raw, |candidate| unwrap_markers(candidate) == &bound[exact]).is_some() {
            return Some(exact);
        }
    }
    let mut work = 8192;
    if let Some(target) = unique(bound, |candidate| {
        shape_in(item, candidate, &mut work, entry)
    }) && work > 0
        && unique(raw, |candidate| {
            shape_in(candidate, &bound[target], &mut work, entry)
        })
        .is_some()
        && work > 0
    {
        return Some(target);
    }
    None
}

fn unique(values: &[Value], mut matches: impl FnMut(&Value) -> bool) -> Option<usize> {
    let mut matching = values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| matches(value).then_some(index));
    let first = matching.next()?;
    matching.next().is_none().then_some(first)
}

pub(super) fn unwrap_markers(mut raw: &Value) -> &Value {
    while let Some(inner) = wrapped_operand(raw) {
        raw = inner;
    }
    raw
}

/// Compare every written operand, treating a binding marker as a slot whose
/// semantic equality is checked by the caller against the selected reading.
fn shape(raw: &Value, bound: &Value, work: &mut usize) -> bool {
    shape_in(raw, bound, work, false)
}

fn shape_in(raw: &Value, bound: &Value, work: &mut usize, entry: bool) -> bool {
    let Some(left) = work.checked_sub(1) else {
        return false;
    };
    *work = left;
    let entry = entry
        && !matches!(raw["$sym"].as_str(), Some("holder" | "reflexive"))
        && !matches!(
            raw["kind"].as_str(),
            Some(
                "Spell"
                    | "Activated"
                    | "Triggered"
                    | "Static"
                    | "Replacement"
                    | "GrantAbility"
                    | "CreateTrigger"
                    | "CreateReplacement"
            )
        );
    let raw = unwrap_markers(raw);
    if raw.get("$sym").is_some() && raw.get("kind").is_none() {
        return true;
    }
    if entry
        && raw["kind"] == "ControllerOf"
        && raw["args"]["kind"] == "EventSubject"
        && bound["kind"] == "AbilityController"
    {
        // The source-entry binding frame uses the incoming controller.
        return true;
    }
    match (raw, bound) {
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| shape_in(a, b, work, entry))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, value)| {
                    b.get(key).is_some_and(|other| {
                        let commutative = key == "AnyOf"
                            || key == "args"
                                && matches!(raw["kind"].as_str(), Some("AllOf" | "AnyOf"));
                        if commutative
                            && let Some((values, others)) = value.as_array().zip(other.as_array())
                        {
                            return same_members(values, others, work, entry);
                        }
                        shape_in(value, other, work, entry)
                    })
                })
        }
        _ => raw == bound,
    }
}

fn same_members(source: &[Value], target: &[Value], work: &mut usize, entry: bool) -> bool {
    if source.len() != target.len() {
        return false;
    }
    let mut remaining: SmallVec<[usize; 8]> = (0..target.len()).collect();
    source.iter().all(|item| {
        let Some(index) = unique_by_index(&remaining, |i| shape_in(item, &target[i], work, entry))
        else {
            return false;
        };
        remaining.swap_remove(index);
        true
    })
}

fn unique_by_index(indices: &[usize], mut matches: impl FnMut(usize) -> bool) -> Option<usize> {
    let mut found = indices
        .iter()
        .enumerate()
        .filter(|(_, value)| matches(**value));
    let (index, _) = found.next()?;
    found.next().is_none().then_some(index)
}
