//! Resolves the reference symbols patterns leave behind, and undoes that for
//! rendering. English refers back with `it` and `target`; the IR uses slots and
//! result ids. Work runs in reading order, by the token each symbol started on.
use crate::model::value::{Value, node};

pub(crate) mod activation_exile;
pub(crate) mod activation_property;
mod addresses;
pub(crate) mod attached_counter_other;
pub(crate) mod branches;
mod card_receipt;
pub(crate) mod chosen_kinds;
mod combat;
mod combinations;
pub(crate) use combinations::combinations;
mod conditional;
mod controller_role;
mod counter_payment;
mod created;
mod damage_actor;
mod damage_counterpart;
pub(crate) mod damage_reflexive;
pub(crate) mod damage_relative;
pub(crate) mod departure_controller;
mod direct_receipts;
mod drafted;
mod event_subjects;
mod events;
pub(crate) mod exile_followups;
mod exile_returns;
pub(crate) mod exiled_card;
mod explicit_attachment;
mod fight_counterpart;
mod filters;
pub(crate) mod group_contrast;
mod historical_death;
mod optional_entered_card;
mod optional_entries;
mod optional_exile_target;
mod ordered_zones;
pub(crate) mod other_filter;
mod payment_move_after;
mod player_event;
pub(crate) mod return_grants;
pub(crate) mod returned_conditionals;
mod search_move;
mod selections;
mod single_receipts;
pub(crate) mod target_contrast;
mod target_populations;
mod target_surface;
use events::scope_for;
mod guards;
pub(crate) mod linked_card_actions;
mod loop_card_focus;
pub(crate) mod member_focus;
pub(crate) mod presentation;
mod qualified;
pub(crate) use filters::operand as filter_operand;
use guards::{
    attaches_to_itself, blocks_itself, cancels_before_choice, condition_placement, copies_itself,
    damage_after_unpaid_sacrifice, graveyard_looks_back, has_cost_as_action, leaves_paid_branch,
    life_margin_order, protection_domain_mismatch, reorders_another_library,
    single_holder_affected, spell_asks_own_cost,
};
mod coin_protocol;
mod holder;
mod move_after;
mod movement;
mod objects;
mod observed;
mod observed_hands;
mod other;
mod other_player;
mod owner_return;
mod paid_self_exile;
pub(crate) mod payments;
mod per_recipient;
pub(crate) use per_recipient::life_amount as life_recipient_amount;
mod postposed_focus;
pub(crate) mod pump_counts;
mod references;
mod reflexive_exiled_card;
mod reflexive_move;
mod reflexive_receipts;
mod reflexive_x;
mod resolution_receipts;
mod results;
mod revealed_card;
mod sacrifice_actor;
mod sacrificed;
mod spell_focus;
pub(crate) mod spell_x;
mod transitions;
mod unresolved_leave_player;
mod value_snapshot;
mod variables;
use references::{acted_on, collect};
pub(crate) use variables::validate_source_payments;

#[derive(Debug, Clone)]
struct Found {
    at: u64,
    /// Operand references, target introductions, then transparent focus wrappers.
    order: u8,
    path: Vec<Step>,
    filter: filters::Context,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Key(String),
    Index(usize),
}

fn symbol_name(value: &Value) -> Option<&str> {
    value.get("$sym").and_then(Value::as_str)
}

fn read_path<'a>(mut value: &'a Value, path: &[Step]) -> Option<&'a Value> {
    for step in path {
        value = match step {
            Step::Key(key) => value.get(key)?,
            Step::Index(index) => value.get(*index)?,
        }
    }
    Some(value)
}

fn at_path<'a>(mut value: &'a mut Value, path: &[Step]) -> Option<&'a mut Value> {
    for step in path {
        value = match step {
            Step::Key(key) => value.get_mut(key)?,
            Step::Index(index) => value.get_mut(*index)?,
        };
    }
    Some(value)
}

#[derive(Default, Clone)]
struct Scope {
    targets: Vec<Value>,
    references: Vec<qualified::Referent>,
    /// Reflexive triggers retain outer slots and declare fresh local addresses.
    target_base: usize,
    /// Reserve outer targets, including ones written after a created trigger.
    target_floor: usize,
    results: results::Results,
    reflexive_receipt: Option<reflexive_receipts::Receipt>,
    defined_x: bool,
    /// Conservative snapshot guard inherited by lexical continuations.
    snapshot_payment: bool,
    possible_announced_x: bool,
    /// Support on a permanent excludes its own source from the target domain.
    support_on_permanent: bool,
    objects: Vec<Value>,
    /// The event or target remains available by name after a source mention.
    named_object: Option<Value>,
    /// What `that creature` can name that `it` does not: the other party to an event.
    others: Vec<Value>,
    players: Vec<Value>,
    /// A plural owner phrase cannot supply one player until a new player is named.
    ambiguous_owner: Option<usize>,
    controller_role: Option<controller_role::Role>,
    /// Explicit provenance: an own-object event supplied only a default player.
    default_object_player: Option<usize>,
    /// The direct top-level ability owns this card-reference guard; never inherited.
    root_card_scope: bool,
    aura_source: bool,
    /// Whether the event carries a number for `that much`.
    event_quantity: Option<events::Quantity>,
    event: events::Frame,
    /// The distinguished event object is provably this ability holder.
    other_source_event: bool,
    /// The exact distinguished damage role proven to be the holder.
    other_source_damage: Option<crate::model::ir::DamageSubject>,
    /// A noncreature Aura's own static: unqualified `other creatures` excludes
    /// the enchanted creature. Nested and granted scopes never inherit it.
    attached_holder: bool,
    /// A noncreature Aura's or Equipment's own trigger, which cannot be one of
    /// the `other creatures` it names. Nested and granted scopes never inherit it.
    attached_trigger: bool,
    /// Combat descriptions retain their attacker when ordinary pronoun focus changes.
    defending_attacker: Option<crate::model::ir::ObjectRef>,
    /// Generated player loops cannot shadow a binding already declared by this ability.
    binding_floor: u64,
    leaving: bool,
    card_name: String,
    /// Which part of an activation cost sacrificed the object it names.
    cost_index: Option<u64>,
    /// The instruction whose choice `it` names across later instructions.
    marked: Option<results::ResultId>,
    /// What `it` names after a trigger's condition, where that differs from `objects`.
    pronoun: Option<Value>,
    /// How many changes of ability holder separate this source from the card.
    holders: u16,
    /// The latest counter choice's result and whether it has at most one object.
    counter_choice: Option<(u64, bool)>,
    /// The most recent manifest/cloak result and whether it is at most one card.
    manifest_result: Option<(u64, bool)>,
    /// Latest token batch, independent of the ability holder and source.
    created_result: Option<(u64, bool)>,
    /// Losing an inferred Player object supplies no default card antecedent.
    objectless_player_event: bool,
    /// Latest drafted card group; only one actor drafting once supplies one card.
    drafted_result: Option<(u64, bool)>,
    exiled_card: Option<exiled_card::Receipt>,
    sacrificed_result: Option<sacrificed::Information>,
}

impl Scope {
    fn object(&self) -> Option<Value> {
        self.objects.last().cloned()
    }
    fn object_pronoun(&self, in_condition: bool) -> Result<Value, String> {
        self.pronoun
            .clone()
            .filter(|_| !in_condition)
            .or_else(|| self.object())
            .ok_or("no object for this pronoun".into())
    }
    fn named(&self) -> Option<Value> {
        self.others.last().or(self.objects.last()).cloned()
    }
    fn player(&self) -> Option<Value> {
        if self.ambiguous_owner == Some(self.players.len()) {
            return None;
        }
        self.players.last().cloned()
    }
    /// A nested scope reads the outer referents and owns its slots and results.
    fn nested(&self) -> Self {
        Self {
            targets: Vec::new(),
            references: self.references.clone(),
            target_base: 0,
            target_floor: 0,
            results: results::Results::default(),
            reflexive_receipt: None,
            defined_x: self.defined_x,
            snapshot_payment: self.snapshot_payment,
            possible_announced_x: self.possible_announced_x,
            support_on_permanent: self.support_on_permanent,
            objects: self.objects.clone(),
            named_object: self.named_object.clone(),
            others: self.others.clone(),
            players: self.players.clone(),
            ambiguous_owner: self.ambiguous_owner,
            controller_role: self.controller_role.clone(),
            default_object_player: None,
            root_card_scope: false,
            aura_source: self.aura_source,
            event_quantity: self.event_quantity,
            event: self.event.clone(),
            other_source_event: self.other_source_event,
            other_source_damage: self.other_source_damage,
            attached_holder: false,
            attached_trigger: false,
            defending_attacker: self.defending_attacker.clone(),
            binding_floor: self.binding_floor,
            leaving: self.leaving,
            card_name: self.card_name.clone(),
            cost_index: self.cost_index,
            marked: self.marked,
            pronoun: self.pronoun.clone(),
            holders: self.holders,
            counter_choice: self.counter_choice,
            manifest_result: self.manifest_result,
            created_result: self.created_result,
            objectless_player_event: self.objectless_player_event,
            drafted_result: self.drafted_result,
            exiled_card: self.exiled_card.clone(),
            sacrificed_result: self.sacrificed_result.clone(),
        }
    }
}

fn ability_kind(value: &Value) -> Option<&str> {
    value.get("kind").and_then(Value::as_str)
}

/// Whether a value holds the unbound `@self`.
fn names_self(value: &Value) -> bool {
    match value {
        Value::Object(object) => {
            matches!(symbol_name(value), Some("self" | "named_source"))
                || object.values().any(names_self)
        }
        Value::Array(items) => items.iter().any(names_self),
        _ => false,
    }
}

/// Resolve one ability in place.
pub fn bind_ability(ability: &mut Value, card_name: &str) -> Result<(), String> {
    bind_held_ability(ability, card_name, Attachment::None)?;
    spell_x::lower(ability)
}

pub use other::Attachment;

/// Does this unbound card attach to creatures without being one?
pub fn attachment(abilities: &Value) -> Attachment {
    other::attachment(abilities)
}

/// Bind one of a card's abilities; `attachment` says what the card attaches to.
pub fn bind_held_ability(
    ability: &mut Value,
    card_name: &str,
    attachment: Attachment,
) -> Result<(), String> {
    bind_held_ability_with_source(ability, card_name, attachment, false)
}

pub(crate) fn bind_held_ability_with_source(
    ability: &mut Value,
    card_name: &str,
    attachment: Attachment,
    permanent_source: bool,
) -> Result<(), String> {
    let reminder_claims = crate::functions::contextual_reminder::take_bound_claims(ability)?;
    let ability = presentation::core_mut(ability);
    crate::functions::copy_subject::prepare(ability)?;
    target_contrast::prepare(ability)?;
    let departure_controller = departure_controller::prepare(ability)?;
    damage_reflexive::prepare(ability)?;
    sacrifice_actor::prepare(ability)?;
    member_focus::prepare(ability)?;
    move_after::prepare(ability)?;
    condition_placement(ability)?;
    if explicit_attachment::global_host(ability, attachment) {
        return Err("the singular enchanted permanent belongs to this Aura".into());
    }
    if explicit_attachment::uncaptured_damage_source(ability, attachment) {
        return Err("the counter belongs to the captured enchanted damage source".into());
    }
    if optional_entered_card::detached_followup(ability) {
        return Err("the followup must use the same optional entrant".into());
    }
    if direct_receipts::unbound_searched_card_test(ability) {
        return Err("the condition tests the card moved by the preceding search".into());
    }
    holder::event_sources(ability, 0)?;
    unresolved_leave_player::prepare(ability)?;
    let paid_self_exile = paid_self_exile::prepare(ability)?;
    let mut scope = scope_for(ability, card_name, 0);
    scope.root_card_scope = true;
    scope.aura_source = matches!(attachment, Attachment::Aura | Attachment::OtherAura);
    scope.attached_holder = attachment == Attachment::Aura && ability["kind"] == "Static";
    scope.attached_trigger = matches!(attachment, Attachment::Aura | Attachment::Equipment)
        && ability["kind"] == "Triggered";
    if controller_role::default_player(ability, &scope) {
        scope.default_object_player = Some(scope.players.len());
    }
    departure_controller::seed(&mut scope, departure_controller);
    scope.binding_floor = per_recipient::binding_floor(ability)?;
    bind_scope(ability, &mut scope)?;
    if exiled_card::names_first_exiled(ability, &scope) {
        return Err("that card is the one an exile-until stopped on".into());
    }
    target_contrast::lower(ability)?;
    group_contrast::lower(ability);
    payments::bind(ability)?;
    guards::optional_target_payment(ability);
    direct_receipts::returned_target_pump(ability);
    direct_receipts::exile_own_tapped_source(ability);
    direct_receipts::conjure_selected_hand_card(ability);
    direct_receipts::protection_from_conditional_choice(ability);
    direct_receipts::exchange_selected_sets(ability);
    direct_receipts::reciprocal_damage_branch(ability);
    direct_receipts::counted_graveyard_return(ability);
    direct_receipts::named_mill_amount(ability);
    if direct_receipts::loses_distributed_recipient(ability) {
        return Err("each opponent has a separate announced target and life amount".into());
    }
    paid_self_exile::lower(ability, paid_self_exile)?;
    if has_cost_as_action(ability) {
        return Err("a payment with a cost of its own is that cost".into());
    }
    if cancels_before_choice(ability) {
        return Err("a declined replacement keeps its event".into());
    }
    if guards::misplaced_domain_controller(ability) {
        return Err("the second controller clause belongs to the counted lands".into());
    }
    if single_holder_affected(ability) {
        return Err("a single holder's pump names that holder".into());
    }
    if reorders_another_library(ability) {
        return Err("cards put back go into the library they came from".into());
    }
    if blocks_itself(ability) {
        return Err("a creature cannot be required to block itself".into());
    }
    if attaches_to_itself(ability) {
        return Err("an arriving Aura or Equipment attaches to another object".into());
    }
    if copies_itself(ability) {
        return Err("an object becomes a copy of another object".into());
    }
    if leaves_paid_branch(ability) {
        return Err("a sentence about an if-you-do branch's targets continues it".into());
    }
    if protection_domain_mismatch(ability) {
        return Err("protection names the domain its quality proves".into());
    }
    if life_margin_order(ability) {
        return Err("a life margin names the starting life total first".into());
    }
    if graveyard_looks_back(ability) {
        return Err("a departure trigger works on the battlefield, not from the graveyard".into());
    }
    if spell_asks_own_cost(ability) {
        return Err("a spell branches on its own optional cost".into());
    }
    if damage_after_unpaid_sacrifice(ability) {
        return Err("damage measured by a sacrifice follows its required payment".into());
    }
    variables::bind(ability)?;
    crate::functions::number_condition::resolve(ability)?;
    exile_followups::lower(ability)?;
    transitions::validate_hidden_returns(ability)?;
    return_grants::lower(ability)?;
    returned_conditionals::lower(ability, &mut scope)?;
    selections::bind(ability)?;
    coin_protocol::lower(ability)?;
    crate::functions::definitions::resolve(ability)?;
    crate::functions::exiled_counts::resolve(ability)?;
    event_subjects::name_captured_targets(ability);
    event_subjects::name_reflexive_sources(ability);
    event_subjects::name_conniving_sources(ability);
    event_subjects::name_enclosed_sources(ability);
    event_subjects::duplicate_hidden_arrivals(ability, true);
    optional_entries::lower(ability);
    reflexive_exiled_card::lower(ability);
    target_populations::lower(ability);
    ordered_zones::lower(ability);
    single_receipts::lower(ability);
    direct_receipts::returned_payment_pump(ability);
    crate::functions::attachment_view::resolution(ability)?;
    spell_focus::check_spell_grants(ability)?;
    crate::functions::contextual_reminder::check_bound_claims(
        ability,
        &reminder_claims,
        permanent_source,
    )
}

fn replace_all(value: &mut Value, old: &Value, new: &Value) {
    crate::traverse::replace(value, old, new);
}

fn result_reference(
    name: &str,
    root: &Value,
    path: &[Step],
    scope: &Scope,
    prior: &references::Contexts,
    introduced: &[references::TargetIntroduction],
) -> Result<Value, String> {
    match name {
        receipt if card_receipt::is_receipt(receipt) => {
            card_receipt::reference(receipt, root, path, prior.before(path, scope), introduced)
        }
        "created_reference" | "created_reference_single" => created::reference(
            prior.before(path, scope),
            name == "created_reference_single",
            false,
        ),
        "created_batch_reference" | "created_named_reference" => {
            created::reference(scope, name == "created_named_reference", true)
        }
        "exiled_card_reference" => exiled_card::reference(prior.before(path, scope), path),
        _ => drafted::reference(root, path, scope, name == "drafted_reference_explicit"),
    }
}

fn prepare_scope_references(root: &mut Value, scope: &Scope) -> Result<(), String> {
    explicit_attachment::enchant_hosts(root);
    observed::inline(root)?;
    search_move::prepare(root)?;
    attached_counter_other::prepare(root)?;
    holder::mark(root, scope.holders);
    events::bind_controller_turn_header(root, scope)
}

fn bind_scope(root: &mut Value, scope: &mut Scope) -> Result<(), String> {
    let root = presentation::core_mut(root);
    prepare_scope_references(root, scope)?;
    let mut found = Vec::new();
    collect(
        root,
        &mut Vec::new(),
        &mut found,
        filters::Context::Outside,
        &mut scope.snapshot_payment,
    );
    references::reserve_targets(root, &found, scope)?;
    // A target starts its own reading, so what its filter names comes first.
    damage_reflexive::sort_references(root, &mut found);
    let mut announcements = Vec::new();
    let mut slots = Vec::new();
    let mut shares = Vec::new();
    let mut shape_objects = false;
    let mut introduced = Vec::new();
    let mut prior = references::Contexts::default();
    for item in found {
        let acted = acted_on(&item.path, root);
        prior.attachment_host(&item.path, root, scope);
        prior.condition(&item.path, root, scope);
        let name = symbol_name(at_path(root, &item.path).ok_or("binder path")?)
            .unwrap_or_default()
            .to_string();
        if bind_marker(root, scope, &item.path, &name, &introduced)? {
            continue;
        }
        let created = scope.created_result.map(|(result, _)| result);
        let entered = optional_entered_card::reference(root, &item.path, &name, created)?;
        let replacement = if let Some(entered) = entered {
            entered
        } else if name == "qualified_object" {
            qualified::bind_at(root, &item.path, scope, &prior, &introduced)?
        } else {
            let node = at_path(root, &item.path).ok_or("binder path")?;
            match name.as_str() {
                "event_subject" => node!({"kind":"EventSubject"}),
                "coin_protocol" => node!("Called"),
                "coin_receipt" => coin_protocol::receipt(root, &item.path)?,
                "created_reference"
                | "created_reference_single"
                | "created_batch_reference"
                | "created_named_reference"
                | "drafted_reference"
                | "drafted_reference_explicit"
                | "exiled_card_reference"
                | "card_receipt"
                | "revealed_card_receipt"
                | "discarded_card_receipt" => {
                    result_reference(&name, root, &item.path, scope, &prior, &introduced)?
                }
                sacrifice_actor::ACTOR => sacrifice_actor::reference(root, &item.path)?,
                "qualified_members" => qualified::members(node, scope)?,
                "group_reference" => {
                    qualified::group_reference(node, prior.before(&item.path, scope))?
                }
                "return_ref" => scope.event.return_card(node["args"][0].clone())?,
                "noun_conjunction" => explicit_attachment::noun_conjunction(node),
                "source_type" => node["args"][0].clone(),
                "remember_operand" if scope.aura_source && node["equipped"] == true => {
                    return Err("an Aura's host is enchanted, not equipped or fortified".into());
                }
                "counter_reference" | "counter_reference_single"
                    if item.filter == filters::Context::Outside =>
                {
                    objects::counter_reference(scope, name == "counter_reference_single")?
                }
                "counter_reference" | "counter_reference_single" => {
                    return Err("counter recipient reference inside a predicate".into());
                }
                "damage_relative_object" => {
                    damage_relative::bind(root, scope, &item, &introduced, &prior)?
                }
                "remember_object" | "remember_operand" | "enchanted_operand" => objects::remember(
                    node,
                    scope,
                    name == "remember_object" || acted,
                    &item.path,
                    &slots,
                )?,
                "owner_return" => owner_return::remember(node, scope, &item.path, &slots)?,
                "selection" => continue,
                "selection_id" => selections::index(node)?,
                "zone_members" => {
                    shape_objects = true;
                    continue;
                }
                "next" | "mark" | "choice_mark" | "marked" | "back" | "prior" | "last_result"
                | "die_roll" => addresses::result(&name, node, scope)?,
                "cost_index" => node!(scope.cost_index.ok_or("no sacrifice in this cost")?),
                "share" => {
                    shares.push(item.path.clone());
                    continue;
                }
                "target" => {
                    references::introduce(
                        root,
                        scope,
                        &item,
                        &mut introduced,
                        &mut slots,
                        &mut prior,
                    )?;
                    continue;
                }
                "support_filter" => {
                    crate::functions::support::bind_filter(node, scope.support_on_permanent)?
                }
                "it" | "current_it" | "loop_card_it" if item.filter == filters::Context::Scalar => {
                    node!({"kind":"Candidate"})
                }
                "it" | "current_it" | "loop_card_it" if item.filter == filters::Context::Query => {
                    return Err("a nested predicate captures an outer filter candidate".into());
                }
                "defined_it" => scope
                    .pronoun
                    .clone()
                    .or_else(|| scope.object())
                    .ok_or("no object at the value definition")?,
                "defined_object" => scope.named().ok_or("no object at the value definition")?,
                "defined_named_object" => scope
                    .preceding()
                    .ok_or("no named object at the value definition")?,
                "defined_player" => scope.player().ok_or("no player at the value definition")?,
                "loop_card_it" => loop_card_focus::reference(prior.before(&item.path, scope))?,
                "it" | "current_it" => {
                    scope.damage_pronoun(&name, root, &item, &introduced, &prior)?
                }
                "another_target_reference" | "other_reference" | "other_filter" => {
                    let domain = node["args"][0].clone();
                    other::resolve_marker(
                        &name,
                        root,
                        &item.path,
                        prior.before(&item.path, scope),
                        &domain,
                        &introduced,
                    )?
                }
                "that_object" => prior
                    .before(&item.path, scope)
                    .named()
                    .ok_or("no object for this reference")?,
                "current_named_object" => activation_exile::sacrificed_or(
                    root,
                    revealed_card::resolve(
                        root,
                        &item.path,
                        scope.root_card_scope,
                        prior.before(&item.path, scope),
                    )?,
                )?,
                "named_object" => prior
                    .before(&item.path, scope)
                    .preceding()
                    .ok_or("no object for this named reference")?,
                "that_much" | "that_many" | "discard_event_amount" => {
                    addresses::quantity(root, scope, &name, &item.path)?
                }
                "next_slot" => node!(scope.target_base + scope.targets.len()),
                "last_slot" => node!(scope.target_base + scope.targets.len().saturating_sub(1)),
                "card_name" => node!(scope.card_name),
                "that_opponent" | "that_player_literal" | "that_player" => {
                    per_recipient::bind(&name, root, &item.path, &introduced, scope, &prior)?
                }
                // Naming this player makes them the one a later `their` reads.
                "defending" => {
                    let player = combat::defending(root, &item.path, scope)?;
                    scope.players.push(player.clone());
                    player
                }
                "other_party" => other_player::resolve(root, &item.path, scope),
                "self" if scope.leaving => node!({"kind": "EventSubject"}),
                "named_source" => holder::named_source(scope, acted)?,
                "self" => holder::source(scope, acted),
                "holder" => holder::bind(node, scope)?,
                "scope" => events::bind_nested(node, scope)?,
                branch if crate::functions::casting_branch(branch) => branches::bind(node, scope)?,
                "conditional_ability" => conditional::bind(node, scope)?,
                // A reflexive trigger has its own targets but shares the ability's results.
                "reflexive" => events::bind_reflexive(node, scope)?,
                "announcement" => {
                    announcements.push(item.path.clone());
                    continue;
                }
                "slot" | "choose" => continue,
                other => return Err(format!("unbound symbol {other}")),
            }
        };
        let value = (damage_relative::ordinary_name(&name).into(), replacement);
        finish_reference(root, scope, &item, value, &prior, &slots, &introduced)?;
    }
    finish_scope(root, scope, slots, shares, announcements, shape_objects)
}

fn finish_reference(
    root: &mut Value,
    scope: &mut Scope,
    item: &Found,
    candidate: (String, Value),
    prior_targets: &references::Contexts,
    introductions: &[(Vec<Step>, usize)],
    introduced: &[references::TargetIntroduction],
) -> Result<(), String> {
    let (name, replacement) = candidate;
    let name = loop_card_focus::ordinary_name(name);
    created::check_scalar(root, &item.path, &replacement, scope)?;
    drafted::check_scalar(root, &item.path, &name, &replacement, scope)?;
    let replacement = reference_context(&name, replacement, item, prior_targets, scope, root)?;
    let replacement = transitions::reference(
        &name,
        root,
        &item.path,
        &transitions::Introductions {
            slots: introductions,
            keys: introduced,
            base: scope.target_base,
        },
        &scope.event,
        replacement,
        scope.counter_choice.map(|(result, _)| result),
    )?;
    if matches!(name.as_str(), "next" | "mark" | "choice_mark") {
        resolution_receipts::record(root, &item.path, &replacement, scope)?;
    }
    *at_path(root, &item.path).ok_or("binder path")? = replacement;
    Ok(())
}

fn bind_marker(
    root: &mut Value,
    scope: &mut Scope,
    path: &[Step],
    name: &str,
    introduced: &[references::TargetIntroduction],
) -> Result<bool, String> {
    Ok(activation_property::marker(root, scope, path, name)?
        || activation_exile::marker(root, path, name)?
        || counter_payment::marker(root, path, name)?
        || damage_reflexive::bind_marker(root, scope, path, name, introduced)?
        || move_after::bind_marker(root, scope, path, name, introduced)?
        || reflexive_receipts::marker(root, scope, path, name, introduced)?
        || member_focus::marker(root, path, name)?
        || other::counterpart_marker(root, scope, path, name)?
        || other::control_count(root, path, name)?
        || pump_counts::marker(root, path, name)?
        || value_snapshot::marker(root, scope, path, name)?
        || drafted::marker(root, scope, path, name)?
        || exiled_card::marker(root, scope, path, name, introduced)?
        || search_move::marker(root, scope, path, name, introduced)?
        || created::bind_marker(root, scope, path, name)?
        || sacrificed::marker(root, scope, path, name)?
        || references::bind_link(root, path, name)?
        || payments::marker(root, scope, path, name)?)
}

fn reference_context(
    name: &str,
    mut replacement: Value,
    item: &Found,
    prior_targets: &references::Contexts,
    scope: &mut Scope,
    root: &Value,
) -> Result<Value, String> {
    replacement = sacrificed::reference(name, replacement, &item.path, root, scope)?;
    objects::check_scalar_reference(name, &replacement, scope)?;
    exiled_card::check_scalar(&replacement, &item.path, scope)?;
    exiled_card::check_permission(root, &replacement, &item.path, scope)?;
    if matches!(
        name,
        "defined_it" | "defined_object" | "defined_named_object"
    ) && item.filter != filters::Context::Outside
        && prior_targets.candidate(&item.path).as_ref() == Some(&replacement)
    {
        if item.filter == filters::Context::Query {
            return Err("a nested predicate captures a defined filter candidate".into());
        }
        replacement = node!({"kind":"Candidate"});
    }
    Ok(replacement)
}

fn finish_scope(
    root: &mut Value,
    scope: &mut Scope,
    mut introductions: Vec<(Vec<Step>, usize)>,
    shares: Vec<Vec<Step>>,
    announcements: Vec<Vec<Step>>,
    shape_objects: bool,
) -> Result<(), String> {
    // A specification can itself hold references, so it moves out last.
    introductions.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
    for (path, slot) in introductions {
        let node = at_path(root, &path).ok_or("binder path")?;
        let mut spec = node["args"][0].take();
        spec["slot"] = node!(scope.target_base + slot);
        scope.targets[slot] = spec;
        *node = node!(scope.target_base + slot);
    }
    // A share names the slot whose total it divides.
    for path in shares {
        let slot = scope
            .targets
            .iter()
            .position(|spec| !spec["distribute"].is_null())
            .ok_or("a share needs a divided target")?;
        *at_path(root, &path).ok_or("binder path")? = node!(scope.target_base + slot);
    }
    strip_choices(root);
    for path in announcements {
        let node = at_path(root, &path).ok_or("binder path")?;
        *node = node!({"targets": scope.targets.clone(), "modes": null});
    }
    per_recipient::lower(root, scope.binding_floor)?;
    filters::strip(root);
    if shape_objects {
        exile_returns::guard(root);
        objects::resolve_shapes(root)?;
    }
    scope.target_floor = scope.target_floor.max(
        scope
            .target_base
            .checked_add(scope.targets.len())
            .ok_or("target address space exhausted")?,
    );
    Ok(())
}

/// A `choose` sentence has done its work once its target is announced.
fn strip_choices(value: &mut Value) {
    match value {
        Value::Object(object) => object.values_mut().for_each(strip_choices),
        Value::Array(items) => {
            items.retain(|item| symbol_name(item) != Some("choose"));
            items.iter_mut().for_each(strip_choices);
        }
        _ => {}
    }
}

/// Reserve the next slot and make the target a referent for what follows.
fn introduce(node: &Value, scope: &mut Scope) -> Result<(), String> {
    let spec = &node["args"][0];
    if !spec.is_object() {
        return Err("a target needs its specification".into());
    }
    let slot = scope.target_base + scope.targets.len();
    let reference = node!({"kind": "Target", "args": {"slot": slot, "index": 0}});
    controller_role::introduce(scope, &reference, spec)?;
    qualified::target(scope, reference.clone(), spec)?;
    scope.others.clear();
    if spec["kind"] == "Player" {
        scope.players.push(reference);
    } else {
        scope.named_object = Some(reference.clone());
        scope.objects.push(reference.clone());
        if spec["kind"] == "DamageRecipient" {
            scope.players.push(reference);
        }
    }
    scope.targets.push(Value::Null);
    Ok(())
}

/// Every place a slot is written, as a path to the number.
fn slot_uses(value: &Value, slot: u64, path: &mut Vec<Step>, out: &mut Vec<Vec<Step>>) {
    match value {
        Value::Object(object) => {
            let kind = value.get("kind").and_then(Value::as_str);
            let args = value.get("args");
            if matches!(kind, Some("Targets" | "DistributedShare"))
                && args.and_then(Value::as_u64) == Some(slot)
            {
                path.push(Step::Key("args".into()));
                out.push(path.clone());
                path.pop();
                return;
            }
            if kind == Some("Target")
                && args.and_then(|a| a.get("slot")).and_then(Value::as_u64) == Some(slot)
            {
                path.push(Step::Key("args".into()));
                path.push(Step::Key("slot".into()));
                out.push(path.clone());
                path.pop();
                path.pop();
                return;
            }
            // A created trigger owns its body's slots, while its event and
            // duration still refer to the creating ability's announced targets.
            if kind == Some("CreateTrigger") {
                for key in ["event", "duration"] {
                    path.push(Step::Key("args".into()));
                    path.push(Step::Key(key.into()));
                    slot_uses(&value["args"][key], slot, path, out);
                    path.pop();
                    path.pop();
                }
                return;
            }
            // A nested ability owns its slots.
            if opens_scope(value) {
                return;
            }
            for name in ["DifferentFromTarget", "SharesLimitWith", "Targets"] {
                if value.get(name).and_then(Value::as_u64) == Some(slot) {
                    path.push(Step::Key(name.into()));
                    out.push(path.clone());
                    path.pop();
                    return;
                }
            }
            // A damage recipient holds its slot in a record, not a kind.
            if value["Target"]["slot"].as_u64() == Some(slot) {
                path.push(Step::Key("Target".into()));
                path.push(Step::Key("slot".into()));
                out.push(path.clone());
                path.pop();
                path.pop();
                return;
            }
            for (key, item) in object {
                path.push(Step::Key(key.clone()));
                slot_uses(item, slot, path, out);
                path.pop();
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                path.push(Step::Index(index));
                slot_uses(item, slot, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

/// The surface forms of an announced scope: each choice of which mention of a
/// slot introduces it. Also permit correlated forms when a lexical operand
/// occurs repeatedly in the semantic constructor.
fn slot_forms(root: &Value, specs: &[Value], body: &[Step]) -> Vec<Value> {
    let Some(order) = references::surface_order(specs) else {
        return Vec::new();
    };
    // Each form records whether a target already has its own `choose` sentence.
    let mut forms = vec![(root.clone(), false)];
    for slot in order {
        let spec = &specs[slot];
        let mut next = Vec::new();
        for (form, chose) in &forms {
            let Some(program) = read_path(form, body) else {
                continue;
            };
            let mut uses = Vec::new();
            let address = spec["slot"].as_u64().unwrap_or(slot as u64);
            slot_uses(program, address, &mut Vec::new(), &mut uses);
            for path in uses {
                let mut copy = form.clone();
                let node = at_path(&mut copy, body).and_then(|b| at_path(b, &path));
                if let Some(node) = node {
                    *node = node!({"$sym": "target", "args": [spec], "at": 0});
                    next.push((copy, *chose));
                }
                if next.len() >= 64 {
                    break;
                }
            }
            // Oracle text gives at most one target its own `choose` sentence. Two or more
            // multiply the surfaces by every combination and print pronoun lists that
            // cannot say which target each pronoun means.
            if !*chose && let Some(chosen) = chosen_form(form, slot, spec, body) {
                next.push((chosen, true));
            }
        }
        if !next.is_empty() {
            forms = next;
        }
    }
    let mut forms: Vec<Value> = forms.into_iter().map(|(form, _)| form).collect();
    // Keep the complete original cross-slot enumeration first. An added form
    // must never become a parent of the old per-slot loops or amplify their
    // pre-existing cap overshoot.
    if forms.len() < 64 {
        let room = 64 - forms.len();
        forms.extend(
            target_surface::correlated(root, specs, body)
                .into_iter()
                .take(room),
        );
    }
    forms
}

/// The form where the target is named by a `choose` sentence before the body.
fn chosen_form(form: &Value, slot: usize, spec: &Value, body: &[Step]) -> Option<Value> {
    let mut copy = form.clone();
    let instructions = at_path(&mut copy, body)?.get_mut("instructions")?;
    let target = node!({"kind": "Target", "args": {
        "slot": {"$sym": "target", "args": [spec], "at": 0},
        "index": 0,
    }});
    let marker = node!({"$sym": "choose", "args": [target], "at": 0});
    instructions.as_array_mut()?.insert(slot.min(1), marker);
    Some(copy)
}

fn path_of(keys: &[&str]) -> Vec<Step> {
    keys.iter().map(|k| Step::Key((*k).to_string())).collect()
}

/// Surface forms of each mode, in place of the bound modes.
fn mode_forms(forms: Vec<Value>) -> Vec<Value> {
    mode_forms_at(forms, "/args/announcement/modes/options", 0, &mut 65_536)
}

fn mode_forms_at(forms: Vec<Value>, pointer: &str, depth: usize, work: &mut usize) -> Vec<Value> {
    let count = forms
        .first()
        .and_then(|f| f.pointer(pointer))
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if count == 0 {
        return forms;
    }
    if depth >= 64 || count > *work {
        return Vec::new();
    }
    let mut out = Vec::new();
    for mut form in forms {
        let Some(modes) = form.pointer_mut(pointer).and_then(Value::as_array_mut) else {
            continue;
        };
        if modes.len() < count {
            continue;
        }
        // Each child announcement owns its own target slots. Expand each
        // sibling once, then fill complete rows in the original order.
        let mut choices = Vec::with_capacity(count);
        for mode in &mut modes[..count] {
            if *work == 0 {
                return Vec::new();
            }
            *work -= 1;
            let specs = mode["announcement"]["targets"]
                .as_array()
                .map_or(&[][..], Vec::as_slice);
            let variants = mode_forms_at(
                slot_forms(mode, specs, &path_of(&["body"])),
                "/announcement/modes/options",
                depth + 1,
                work,
            );
            let mut wrapped = Vec::new();
            for variant in variants.into_iter().take(64 - out.len()) {
                if *work == 0 {
                    return Vec::new();
                }
                *work -= 1;
                wrapped.push(node!({"$sym": "scope", "args": [variant], "at": 0}));
            }
            *mode = Value::Null;
            choices.push(wrapped);
        }
        let mut exhausted = false;
        combinations(&choices, 64 - out.len(), |row| {
            if *work < row.len() {
                exhausted = true;
                return;
            }
            *work -= row.len();
            let mut copy = form.clone();
            let modes = copy
                .pointer_mut(pointer)
                .and_then(Value::as_array_mut)
                .expect("mode options");
            for (mode, &variant) in modes.iter_mut().zip(row) {
                *mode = variant.clone();
            }
            out.push(copy);
        });
        if exhausted {
            return Vec::new();
        }
        if out.len() == 64 {
            break;
        }
    }
    out
}

/// Whether a value owns an announcement. Reflexive triggers own slots too,
/// while their result ids still belong to the creating ability.
fn opens_scope(value: &Value) -> bool {
    matches!(
        ability_kind(value),
        Some("Spell" | "Activated" | "Triggered" | "ReflexiveTrigger" | "CreateTrigger")
    ) && value["args"].get("announcement").is_some()
}

/// Where the outermost abilities below `value` are.
fn nested_scopes(value: &Value, path: &mut Vec<Step>, out: &mut Vec<Vec<Step>>) {
    let mut descend = |key: Step, item: &Value| {
        path.push(key);
        if opens_scope(item) {
            out.push(path.clone());
        } else {
            nested_scopes(item, path, out);
        }
        path.pop();
    };
    match value {
        Value::Object(object) => {
            for (key, item) in object {
                descend(Step::Key(key.clone()), item);
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                descend(Step::Index(index), item);
            }
        }
        _ => {}
    }
}

/// `forms` with each ability nested inside them replaced by its own surface forms.
/// Each form finds its own nested abilities: a `choose` sentence shifts the
/// instructions after it.
fn nested_forms(forms: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::new();
    for form in forms {
        if out.len() >= 64 {
            break;
        }
        let mut paths = Vec::new();
        nested_scopes(&form, &mut Vec::new(), &mut paths);
        if paths.is_empty() {
            out.push(form);
            continue;
        }
        // nested_scopes stops at the first scope on each path. Changing
        // one of these siblings cannot change the variants of another.
        let mut skeleton = form;
        let mut choices = Vec::with_capacity(paths.len());
        for path in &paths {
            let inner = std::mem::take(at_path(&mut skeleton, path).expect("nested scope"));
            let mut variants = unbind_ability(&inner);
            // Literal recipes, such as Map tokens, use a bound ability.
            if !variants.contains(&inner) {
                variants.push(inner);
            }
            choices.push(variants);
        }
        combinations(&choices, 64 - out.len(), |row| {
            let mut copy = skeleton.clone();
            for (path, &variant) in paths.iter().zip(row) {
                *at_path(&mut copy, path).expect("nested scope") = variant.clone();
            }
            out.push(copy);
        });
    }
    out
}

/// Abilities in the binder's normal form, for fixtures recorded before it: a guarded
/// entry is a payment, a reflexive exile names its receipt and an optional target is its
/// whole population.
#[cfg(test)]
pub(crate) fn lowered(abilities: &Value) -> Value {
    let mut abilities = abilities.clone();
    optional_entries::lower(&mut abilities);
    reflexive_exiled_card::lower(&mut abilities);
    target_populations::lower(&mut abilities);
    ordered_zones::lower(&mut abilities);
    single_receipts::lower(&mut abilities);
    crate::test_support::fixture_abilities(&abilities)
}

/// The canonical form of [`lowered`] abilities.
#[cfg(test)]
pub(crate) fn normal_form(abilities: &Value) -> Value {
    crate::engine::canonical_abilities(&lowered(abilities)).expect("canonical fixture abilities")
}

/// The surface forms of an ability, and of the abilities inside it.
pub fn unbind_ability(ability: &Value) -> Vec<Value> {
    // The printer's rules spell an optional population as its one chosen object, a
    // hidden arrival's duplicate as a duplicate of that card, a guarded entry as an
    // optional action and a reflexive receipt as the linked exiled card.
    let mut scalar = ability.clone();
    let singles = single_receipts::surface(&mut scalar);
    let populations = target_populations::surface(&mut scalar);
    let duplicates = event_subjects::duplicate_hidden_arrivals(&mut scalar, false);
    let entries = optional_entries::surface(&mut scalar);
    let receipts = reflexive_exiled_card::surface(&mut scalar);
    if !(singles || populations || duplicates || entries || receipts) {
        return unbind_view(ability);
    }
    let mut forms = unbind_view(&scalar);
    for form in unbind_view(ability) {
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    forms
}

fn unbind_view(ability: &Value) -> Vec<Value> {
    presentation::forms(ability).unwrap_or_else(|| nested_forms(own_forms(ability)))
}

/// The surface forms of an ability's own slots and modes.
fn own_forms(ability: &Value) -> Vec<Value> {
    let mut plain;
    let original = ability;
    let mut ability = ability;
    if variables::entry(ability) || variables::activation(ability) {
        plain = ability.clone();
        if variables::surface(&mut plain).is_err() {
            return Vec::new();
        }
        ability = &plain;
    }
    let mut forms = spelled_forms(ability);
    if let Some(tribute) = event_subjects::tribute_surface(ability) {
        forms.extend(spelled_forms(&tribute));
    }
    if let Some(hand) = observed_hands::surface(ability) {
        forms.extend(spelled_forms(&hand));
    }
    if let Ok(Some(receipts)) = counter_payment::surface(ability) {
        forms.extend(spelled_forms(&receipts));
    }
    if let Ok(Some(attached)) = attached_counter_other::surface(ability) {
        forms.extend(spelled_forms(&attached));
    }
    // Keep ordinary spellings first. Only a proven damage actor/recipient pair
    // receives the extra lexical reflexive spelling view.
    let mut reflexive = ability.clone();
    if damage_reflexive::surface(&mut reflexive) {
        forms.extend(spelled_forms(&reflexive));
    }
    let mut receipt = ability.clone();
    if exiled_card::surface(&mut receipt) {
        forms.extend(spelled_forms(&receipt));
    }
    let mut recipients = ability.clone();
    if per_recipient::surface(&mut recipients).is_ok() && recipients != *ability {
        forms.extend(spelled_forms(&recipients));
    }
    if let Some(aura) = events::Frame::of_ability(ability).aura_destination() {
        let mut returning = ability.clone();
        replace_all(&mut returning, &aura, &node!({"kind":"Source"}));
        if returning != *ability {
            forms.extend(spelled_forms(&returning));
        }
    }
    let mut inline = ability.clone();
    if selections::surface(&mut inline).is_ok() && inline != *ability {
        forms.extend(spelled_forms(&inline));
    }
    if let Some(entering) = variables::subject_x_surface(original) {
        forms.extend(spelled_forms(&entering));
    }
    // The card's own name can stand for the event's subject only when the event is its own.
    if !names_itself(&ability["args"]["event"]) {
        return forms;
    }
    let mut named = ability.clone();
    replace_all(
        &mut named,
        &node!({"kind": "EventSubject"}),
        &node!({"kind":"Source"}),
    );
    if let Some(destination) = events::Frame::of_ability(ability).source_destination() {
        replace_all(&mut named, &destination, &node!({"kind":"Source"}));
    }
    if named == *ability {
        return forms;
    }
    let mut all = spelled_forms(&named);
    if crate::model::canonical::event_subject_names_source(&ability["args"]["event"]) {
        // A proved subject view must reach the bounded nested-form product.
        // Prefixing all named variants can otherwise exhaust it before the
        // event-subject condition or body is tried.
        forms.extend(all);
        return forms;
    }
    all.extend(forms);
    all
}

/// Whether an event is about the card that has the ability, not about others than it.
fn names_itself(event: &Value) -> bool {
    match event {
        Value::Object(object) => {
            object.get("kind").and_then(Value::as_str) != Some("Not")
                && (*event == node!({"kind": "SameObject", "args": {"kind": "Source"}})
                    || object.values().any(names_itself))
        }
        Value::Array(items) => items.iter().any(names_itself),
        _ => false,
    }
}

fn spelled_forms(ability: &Value) -> Vec<Value> {
    let mut ability = ability.clone();
    if payments::surface(&mut ability).is_err() {
        return Vec::new();
    }
    let specs = ability["args"]["announcement"]["targets"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let forms = mode_forms(slot_forms(&ability, &specs, &path_of(&["args", "body"])));
    let mut forms = qualified::spelling_forms(forms, &specs);
    for form in &mut forms {
        guards::resolution_surface(form);
    }
    forms
}

#[cfg(test)]
mod mode_surface_tests {
    use super::*;

    #[test]
    fn nested_modes_bound_depth_work_and_candidate_count() {
        let leaf = node!({"announcement":{"targets":[],"modes":null},"body":{}});
        let root =
            node!({"args":{"announcement":{"modes":{"options":[leaf.clone(),leaf.clone()]}}}});
        let original = root.clone();
        assert_eq!(mode_forms(vec![root.clone(); 100]).len(), 64);
        assert!(
            mode_forms_at(
                vec![root.clone()],
                "/args/announcement/modes/options",
                0,
                &mut 3,
            )
            .is_empty()
        );
        assert_eq!(root, original);
        let mut nested = leaf;
        for _ in 0..65 {
            nested = node!({"announcement":{"targets":[],"modes":{"options":[nested]}},"body":{}});
        }
        let deep = node!({"args":{"announcement":{"modes":{"options":[nested]}}}});
        assert!(mode_forms(vec![deep]).is_empty());
    }
}
