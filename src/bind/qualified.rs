//! Noun-qualified references retain introduced objects across token creation.
use super::{Scope, node};
use crate::model::ir::ObjectKind;
use crate::model::mtg_types::{CardType, SubType};
use crate::model::value::Value;
use crate::traverse::{Visit, rewrite};
use std::sync::Arc;

mod groups;
pub(super) use groups::reference as group_reference;

#[derive(Clone)]
pub(super) struct Referent {
    pub(super) other_target: Option<Arc<super::other::Target>>,
    reference: Value,
    kinds: Vec<ObjectKind>,
    types: Vec<CardType>,
    subtypes: Vec<SubType>,
    single: bool,
}

fn labels(value: &Value, types: &mut Vec<CardType>, subtypes: &mut Vec<SubType>) {
    match value["kind"].as_str() {
        Some("CardType") => {
            if let Ok(kind) = crate::model::value::from_value(&value["args"]) {
                types.push(kind);
            }
        }
        Some("Subtype") => {
            if let Ok(kind) = crate::model::value::from_value(&value["args"]) {
                subtypes.push(kind);
            }
        }
        Some("AllOf") => {
            if let Some(items) = value["args"].as_array() {
                for child in items {
                    labels(child, types, subtypes);
                }
            }
        }
        Some("AnyOf") => {
            let Some((first, rest)) = value["args"]
                .as_array()
                .and_then(|items| items.split_first())
            else {
                return;
            };
            let (mut common_types, mut common_subtypes) = (Vec::new(), Vec::new());
            labels(first, &mut common_types, &mut common_subtypes);
            for child in rest {
                let (mut types, mut subtypes) = (Vec::new(), Vec::new());
                labels(child, &mut types, &mut subtypes);
                common_types.retain(|kind| contains(&types, kind));
                common_subtypes.retain(|kind| contains(&subtypes, kind));
            }
            types.extend(common_types);
            subtypes.extend(common_subtypes);
        }
        _ => {}
    }
}

fn described(reference: Value, kinds: Vec<ObjectKind>, filter: &Value, single: bool) -> Referent {
    let mut entry = Referent {
        other_target: None,
        reference,
        kinds,
        types: Vec::new(),
        subtypes: Vec::new(),
        single,
    };
    labels(filter, &mut entry.types, &mut entry.subtypes);
    entry
}

pub(super) fn selector(event: &Value) -> Option<&Value> {
    if let Some(inner) = super::events::inner(event) {
        return selector(inner);
    }
    super::events::object_event(event)
        .or_else(|| event.pointer("/Player/objects"))
        .or_else(|| event.pointer("/Attack/attackers"))
}

pub(super) fn event(reference: Value, filter: &Value, moved: bool, spell: bool) -> Referent {
    let mut kinds = vec![if spell {
        ObjectKind::Spell
    } else {
        ObjectKind::Permanent
    }];
    if moved {
        kinds.push(ObjectKind::Card);
    }
    described(reference, kinds, filter, true)
}

fn push(scope: &mut Scope, entry: Referent) -> Result<(), String> {
    if scope.references.len() >= 4096 {
        return Err("qualified reference context limit".into());
    }
    scope.references.push(entry);
    Ok(())
}

pub(super) fn moved(
    scope: &mut Scope,
    reference: Value,
    kind: ObjectKind,
    filter: &Value,
) -> Result<(), String> {
    push(scope, described(reference, vec![kind], filter, true))
}

pub(super) fn target(scope: &mut Scope, reference: Value, spec: &Value) -> Result<(), String> {
    let Some(domain) = spec["kind"].get("Object") else {
        return Ok(());
    };
    let kind: ObjectKind =
        crate::model::value::from_value(&domain["kind"]).map_err(|e| e.to_string())?;
    let single = ["Exactly", "UpTo", "AsManyAsCan"].iter().any(|tag| {
        let amount = &spec["count"][tag];
        amount["kind"] == "Constant" && amount["args"].as_u64().is_some_and(|n| n <= 1)
    });
    let mut entry = described(reference.clone(), vec![kind], &spec["filter"], single);
    entry.other_target = super::other::target(&reference, spec).map(Arc::new);
    push(scope, entry)
}

pub(super) fn created(
    scope: &mut Scope,
    operation: &Value,
    result: u64,
    single: bool,
) -> Result<(), String> {
    let mut entry = described(
        node!({"kind":"Result","args":{"result":result,"phase":"After","index":0}}),
        vec![ObjectKind::Permanent],
        &Value::Null,
        single,
    );
    if let Some(definition) = operation["args"]["tokens"][0]["recipe"].get("Defined") {
        entry.types = crate::model::value::from_value(&definition["card_types"])
            .map_err(|e| e.to_string())?;
        entry.subtypes =
            crate::model::value::from_value(&definition["subtypes"]).map_err(|e| e.to_string())?;
    } else if let Some(copy) = operation["args"]["tokens"][0]["recipe"].get("Copy") {
        if let Some(source) = scope
            .references
            .iter()
            .rev()
            .find(|entry| entry.reference == copy["object"])
        {
            entry.types = source.types.clone();
            entry.subtypes = source.subtypes.clone();
        }
        // The single additive exception describes each newly created copy,
        // even when the printed information of the copied card is unknown.
        if let Some([change]) = copy["exceptions"].as_array().map(Vec::as_slice)
            && change["kind"] == "Subtypes"
            && let Some(types) = change["args"]["Add"].as_array()
            && types.iter().all(crate::model::subtype::creature_subtype)
        {
            let added: Vec<SubType> = crate::model::value::from_value(&change["args"]["Add"])
                .map_err(|e| e.to_string())?;
            entry.subtypes.extend(added);
        }
    }
    push(scope, entry)
}

fn contains<T: crate::model::tree::ToTree>(items: &[T], item: &T) -> bool {
    let Ok(wanted) = crate::model::value::to_value(item) else {
        return false;
    };
    items.iter().any(|candidate| {
        crate::model::value::to_value(candidate).is_ok_and(|value| value == wanted)
    })
}

fn matches(entry: &Referent, kind: &ObjectKind, filter: &Value) -> bool {
    entry.single && describes(entry, kind, filter)
}

fn describes(entry: &Referent, kind: &ObjectKind, filter: &Value) -> bool {
    if !entry.kinds.contains(kind) {
        return false;
    }
    match filter["kind"].as_str() {
        Some("Any") => true,
        Some("CardType") => crate::model::value::from_value::<CardType>(&filter["args"])
            .is_ok_and(|kind| contains(&entry.types, &kind)),
        Some("Subtype") => crate::model::value::from_value::<SubType>(&filter["args"])
            .is_ok_and(|kind| contains(&entry.subtypes, &kind)),
        _ => false,
    }
}

pub(super) fn created_matches(scope: &Scope, result: u64, filter: &Value) -> bool {
    let reference = node!({"kind":"Result","args":{"result":result,"phase":"After","index":0}});
    scope.preceding() == Some(reference.clone())
        && scope.references.iter().any(|entry| {
            entry.reference == reference && describes(entry, &ObjectKind::Permanent, filter)
        })
}

pub(super) fn known_scalar(
    scope: &Scope,
    reference: &Value,
    kind: &ObjectKind,
    filter: &Value,
) -> bool {
    scope
        .references
        .iter()
        .any(|entry| entry.reference == *reference && matches(entry, kind, filter))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NounUse {
    Ordinary,
    Controller,
    ExplicitAntecedent,
}

impl NounUse {
    pub(super) fn at(root: &mut Value, path: &[super::Step]) -> Self {
        use super::Step::{Index, Key};
        if matches!(path, [Key(args), Key(cost), Key(parts), Index(_), Key(part), ..]
            if args == "args" && cost == "cost" && parts == "parts" && part == "Sacrifice")
            || path.windows(3).any(|part| {
                matches!(part, [Key(action), Key(prepare), Key(object)]
                    if action == "action" && prepare == "Prepare" && object == "object")
            })
        {
            return Self::ExplicitAntecedent;
        }
        if let Some((Key(field), parent)) = path.split_last()
            && field == "args"
            && super::at_path(root, parent).is_some_and(|operand| operand["kind"] == "ControllerOf")
        {
            return Self::Controller;
        }
        Self::Ordinary
    }
}

pub(super) fn bind_at(
    root: &mut Value,
    path: &[super::Step],
    scope: &Scope,
    contexts: &super::references::Contexts,
    introduced: &[super::references::TargetIntroduction],
) -> Result<Value, String> {
    if let Some(counterpart) =
        super::fight_counterpart::reference(root, path, introduced, scope, contexts)?
    {
        return Ok(counterpart);
    }
    let announced = super::transitions::announcement(root, path);
    let noun_use = NounUse::at(root, path);
    let node = super::at_path(root, path).ok_or("qualified reference path")?;
    let resolved = resolve(node, contexts.before(path, scope), announced, noun_use)?;
    super::damage_counterpart::recipient(root, path, introduced, scope, contexts, resolved)
}

pub(super) fn resolve(
    node: &Value,
    scope: &Scope,
    announced: bool,
    noun_use: NounUse,
) -> Result<Value, String> {
    let args = node["args"]
        .as_array()
        .ok_or("qualified reference operands")?;
    let kind: ObjectKind = crate::model::value::from_value(&args[0]).map_err(|e| e.to_string())?;
    // Preserve a positively described lexical focus. Otherwise an explicit
    // noun may recover one earlier compatible introduction across an unrelated
    // action; numeric proximity alone never breaks a genuine ambiguity.
    if scope.created_result.is_none() && args[1]["kind"] != "Subtype" {
        return preceding_typed(scope, &kind, &args[1], announced, noun_use);
    }
    scope
        .references
        .iter()
        .rev()
        .find(|entry| {
            (!announced || entry.reference["kind"] != "Result") && matches(entry, &kind, &args[1])
        })
        .or_else(|| {
            scope.references.iter().rev().find(|entry| {
                entry.single
                    && (!announced || entry.reference["kind"] != "Result")
                    && entry.kinds.contains(&kind)
                    && entry.types.is_empty()
                    && entry.subtypes.is_empty()
            })
        })
        .map(|entry| entry.reference.clone())
        .ok_or("no introduced object matches the reference noun".into())
}

fn preceding_typed(
    scope: &Scope,
    kind: &ObjectKind,
    filter: &Value,
    announced: bool,
    noun_use: NounUse,
) -> Result<Value, String> {
    let eligible = |entry: &&Referent| {
        (!announced || entry.reference["kind"] != "Result") && matches(entry, kind, filter)
    };
    let legacy = scope.preceding().filter(|reference| {
        noun_use == NounUse::Ordinary
            || reference["kind"] != "Source"
            || scope.objects.len() > 1
            || scope.pronoun.as_ref() == Some(reference)
    });
    if filter["kind"] == "Any" && kind != &ObjectKind::Spell
        || scope
            .references
            .iter()
            .filter(eligible)
            .any(|entry| Some(&entry.reference) == legacy.as_ref())
    {
        return legacy.ok_or("no preceding object".into());
    }
    let mut unique: Option<&Value> = None;
    for entry in scope.references.iter().filter(eligible) {
        if unique.is_some_and(|reference| *reference != entry.reference) {
            return Err("qualified noun has multiple compatible antecedents".into());
        }
        unique = Some(&entry.reference);
    }
    let described_focus = noun_use == NounUse::Controller
        && scope
            .references
            .iter()
            .any(|entry| Some(&entry.reference) == legacy.as_ref() && !entry.types.is_empty());
    unique
        .cloned()
        .or_else(|| {
            (kind != &ObjectKind::Spell && !described_focus)
                .then_some(legacy)
                .flatten()
        })
        .ok_or("no preceding object".into())
}

pub(super) fn card(scope: &Scope) -> Result<Value, String> {
    if let Some(reference) = super::exiled_card::card(scope) {
        return Ok(reference);
    }
    if let Some(reference) = super::drafted::card(scope) {
        return reference;
    }
    if scope.created_result.is_some() {
        if let Some(entry) = scope
            .references
            .iter()
            .rev()
            .find(|entry| entry.single && entry.kinds.contains(&ObjectKind::Card))
        {
            return Ok(entry.reference.clone());
        }
        return Err("token creation supplies no card referent".into());
    }
    if scope.objectless_player_event
        && scope.objects.len() == 1
        && scope.objects[0] == node!({"kind":"Source"})
        && scope.others.is_empty()
    {
        return Err("an objectless player event supplies no card antecedent".into());
    }
    scope
        .preceding()
        .ok_or("no named object for this reference".into())
}

pub(super) fn members(node: &Value, scope: &Scope) -> Result<Value, String> {
    let reference = node["args"]
        .get(0)
        .ok_or("qualified members need a reference")?;
    if let Some((result, single)) = scope.created_result
        && *reference == node!({"kind":"Result","args":{"result":result,"phase":"After","index":0}})
    {
        if !single {
            return Err("a qualified singular noun cannot select a token batch member".into());
        }
        return Ok(node!({"kind":"Created","args":result}));
    }
    Ok(node!({"kind":"One","args":reference}))
}

/// Supply one bounded extra spelling form from current operands. The ordinary
/// form remains available for literal templates; reparsing still proves meaning.
pub(super) fn spelling_forms(forms: Vec<Value>, specs: &[Value]) -> Vec<Value> {
    let mut descriptions = Vec::new();
    for spec in specs {
        if let Some(domain) = spec["kind"].get("Object")
            && let Ok(kind) = crate::model::value::from_value::<ObjectKind>(&domain["kind"])
        {
            descriptions.push(described(
                node!({"kind":"Target","args":{
                    "slot":spec["slot"],"index":0
                }}),
                vec![kind],
                &spec["filter"],
                true,
            ));
        }
    }
    let mut out = forms.clone();
    for form in forms {
        if out.len() >= 64 {
            break;
        }
        let mut copy = form.clone();
        let event = &form["args"]["event"];
        let mut local = descriptions.clone();
        if let Some(filter) = selector(event) {
            let moved =
                event.get("ZoneChange").is_some() || event.get("ZoneChangeFromElsewhere").is_some();
            local.push(self::event(
                node!({"kind":"EventSubject"}),
                filter,
                moved,
                false,
            ));
            if let Ok(current) = super::events::Frame::of_ability(&form)
                .reference(node!({"kind":"EventSubject"}), true)
                && current != node!({"kind":"EventSubject"})
            {
                local.push(described(current, vec![ObjectKind::Card], filter, true));
            }
        }
        let mut seen = false;
        if let Some(body) = copy.get_mut("args").and_then(|args| args.get_mut("body")) {
            qualify_print(body, &local, &mut seen);
        }
        if copy != form {
            out.push(copy);
        }
        let subject = node!({"kind":"EventSubject"});
        if let Some(entry) = local
            .iter()
            .find(|entry| entry.reference == subject && !entry.subtypes.is_empty())
        {
            let room = 64usize.saturating_sub(out.len());
            out.extend(noun_uses(&form, entry).into_iter().take(room));
        }
        for entry in role_referents(event) {
            if !entry.subtypes.is_empty() {
                let room = 64usize.saturating_sub(out.len());
                out.extend(noun_uses(&form, &entry).into_iter().take(room));
            }
        }
    }
    out
}

/// Event roles a later use may name by the subtype that introduced them: a
/// damage event's subject ("that Archer deals that much damage") and the other
/// creature of a block ("destroy that Wall").
fn role_referents(mut event: &Value) -> Vec<Referent> {
    while let Some(inner) = super::events::inner(event) {
        event = inner;
    }
    let mut out = Vec::new();
    if let Some(damage) = event.get("Damage") {
        let filter = match damage["subject"].as_str() {
            Some("Source") => Some(&damage["sources"]),
            Some("Recipient") => damage["recipients"].get("Objects"),
            _ => None,
        };
        if let Some(filter) = filter {
            let subject = node!({"kind":"EventSubject"});
            out.push(described(
                subject,
                vec![ObjectKind::Permanent],
                filter,
                true,
            ));
        }
    }
    if let Some(pair) = event.get("Pair") {
        let role = match pair["event"].as_str() {
            Some("BecomesBlockedBy") => Some("Blocker"),
            Some("Blocks") => Some("Attacker"),
            _ => None,
        };
        if let Some(role) = role {
            let other = node!({"kind":"BlockPair","args":role});
            out.push(described(
                other,
                vec![ObjectKind::Permanent],
                &pair["others"],
                true,
            ));
        }
    }
    out
}

/// At most this many uses of an event's subject are offered spelled by its noun.
const USES: usize = 4;

/// The ability with one use of its event's subject spelled by the subtype that
/// introduced it, each use in turn: "Whenever a Sliver becomes blocked, that
/// Sliver gets +1/+1". The other uses keep their pronouns.
fn noun_uses(form: &Value, entry: &Referent) -> Vec<Value> {
    let Some(spelling) = spelling(entry) else {
        return Vec::new();
    };
    let mut forms = Vec::new();
    for at in 0..USES {
        let mut copy = form.clone();
        let (mut uses, mut spelled) = (0, false);
        if let Some(body) = copy.pointer_mut("/args/body") {
            rewrite(body, &mut |node| {
                if spelled || *node != entry.reference {
                    return if spelled {
                        Visit::Skip
                    } else {
                        Visit::Children
                    };
                }
                if uses == at {
                    *node = spelling.clone();
                    spelled = true;
                }
                uses += 1;
                Visit::Skip
            });
        }
        if !spelled {
            break;
        }
        forms.push(copy);
    }
    forms
}

fn qualify_print(value: &mut Value, descriptions: &[Referent], seen: &mut bool) {
    if super::opens_scope(value) {
        return;
    }
    // A predicate can repeat its event's introduced noun before any token
    // creation. Qualify just that object operand; embedded controller/owner
    // references keep their independent possessive wording in the same form.
    if value["kind"] == "ObjectMatches"
        && let Some(object) = value.pointer_mut("/args/object")
        && let Some(entry) = descriptions.iter().find(|entry| entry.reference == *object)
        && let Some(spelling) = spelling(entry)
    {
        *object = spelling;
    }
    // A target introduction already contains its symbolic slot marker, so
    // only plain later uses match these descriptions. Reparsing proves which
    // noun is valid after intervening targets/actions.
    if (*seen || value["kind"] == "Target")
        && let Some(entry) = descriptions.iter().find(|entry| entry.reference == *value)
        && let Some(spelling) = spelling(entry)
    {
        *value = spelling;
        return;
    }
    match value {
        Value::Object(fields) => {
            let create = fields
                .get("kind")
                .is_some_and(|kind| kind == "CreateTokens");
            for child in fields.values_mut() {
                qualify_print(child, descriptions, seen);
            }
            *seen |= create;
        }
        Value::Array(items) => {
            for child in items {
                qualify_print(child, descriptions, seen);
            }
        }
        _ => {}
    }
}

fn spelling(entry: &Referent) -> Option<Value> {
    if !entry.single {
        return None;
    }
    if entry.kinds.first() == Some(&ObjectKind::Card) {
        return Some(node!({"$sym":"current_named_object","args":[]}));
    }
    let filter = if let Some(subtype) = entry.subtypes.first() {
        node!({"kind":"Subtype","args":subtype})
    } else {
        let kind = entry.types.first()?;
        node!({"kind":"CardType","args":kind})
    };
    Some(node!({"$sym":"qualified_object","args":[entry.kinds[0],filter]}))
}

/// A drafted card's type is unknown until the draft resolves. Do not infer a
/// creature/permanent from the spellbook or the creating ability's holder.
pub(super) fn drafted(scope: &mut Scope, result: u64, single: bool) -> Result<(), String> {
    push(
        scope,
        described(
            node!({"kind":"Result","args":{"result":result,"phase":"After","index":0}}),
            vec![ObjectKind::Card],
            &Value::Null,
            single,
        ),
    )
}

#[cfg(test)]
#[path = "qualified_tests.rs"]
mod tests;
