//! A proven one-card receipt is tested and measured as that card. After one card moves,
//! "if it's a land card" is `ObjectMatches(Result{index:0})`, not a count of the moved
//! land cards above zero, and "its mana value" is that card's property, not a sum.
//!
//! The proof comes from the receipt's operation: one target, a top card, a one-card
//! choice, observation or search. A requested amount proves nothing: a mill or discard
//! of one can become several. A loop's receipts collect every run, a branch proves
//! nothing to its siblings or its enclosing program, and an independent ability starts
//! over; created triggers and selections see the receipts around them.
use crate::model::value::{Value, node};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Default)]
struct Objects {
    cards: bool,
    one: bool,
}

#[derive(Clone, Copy, Default)]
struct Receipt {
    before: Objects,
    after: Objects,
    selected: Objects,
}

#[derive(Clone, Default)]
struct Frame {
    results: BTreeMap<u64, Receipt>,
    written: BTreeSet<u64>,
    targets: BTreeMap<u64, Objects>,
    prepared: BTreeMap<u64, Objects>,
    activation_cards: Vec<Value>,
}

const LOOPS: &[&str] = &[
    "ForEachPlayer",
    "ForEachPlayerInTurnOrder",
    "ForEachPlayerInChosenOrder",
    "ForEachObject",
    "Repeatable",
    "RepeatableWithLimit",
];
const CLOSURES: [&str; 6] = [
    "CreateTrigger",
    "CreateDelayedTrigger",
    "CreateReplacement",
    "ReflexiveTrigger",
    "WithSelections",
    "EachPlayer",
];

fn kind(node: &Value) -> &str {
    node.get("kind").and_then(Value::as_str).unwrap_or_default()
}

fn constant_one(expr: &Value) -> bool {
    *expr == node!({"kind":"Constant","args":1})
}

fn one(count: &Value) -> bool {
    ["Exactly", "UpTo", "AsManyAsCan"]
        .iter()
        .any(|bound| count.get(bound).is_some_and(constant_one))
}

/// Whether `node` is an ability, which starts a frame of its own. Other enums share
/// some of these names (an `Expr::Conditional`, an `Operation::Keyword`).
fn is_ability(node: &Value) -> bool {
    let args = &node["args"];
    match kind(node) {
        "Spell" | "Activated" | "Triggered" => args.get("body").is_some(),
        "Replacement" => args.get("event").is_some(),
        "Scoped" => args.get("ability").is_some(),
        "Conditional" => args["then"].is_array(),
        "Static" | "CostBranch" | "CostOptions" => args.is_object(),
        _ => false,
    }
}

fn is_mode(node: &Value) -> bool {
    ["announcement", "body", "weight"]
        .iter()
        .all(|key| node.get(key).is_some())
}

impl Frame {
    fn transition(&self, moved: &Value) -> Objects {
        moved["result"]
            .as_u64()
            .and_then(|result| self.results.get(&result))
            .map(|receipt| {
                if moved["phase"] == "Before" {
                    receipt.before
                } else {
                    receipt.after
                }
            })
            .unwrap_or_default()
    }

    fn objects(&self, set: &Value) -> Objects {
        let args = &set["args"];
        let numbered = |map: &BTreeMap<u64, Objects>| {
            args.as_u64()
                .and_then(|key| map.get(&key))
                .copied()
                .unwrap_or_default()
        };
        match kind(set) {
            "Zone" => Objects {
                cards: args["kind"] == "Card",
                one: false,
            },
            "One" => Objects {
                cards: match kind(args) {
                    "Target" => args["args"]["slot"]
                        .as_u64()
                        .and_then(|slot| self.targets.get(&slot))
                        .is_some_and(|target| target.cards),
                    "Query" => self.objects(&args["args"]["objects"]).cards,
                    "Result" => self.transition(&args["args"]).cards,
                    _ => false,
                },
                one: true,
            },
            "Targets" => numbered(&self.targets),
            "Prepared" => numbered(&self.prepared),
            "Take" => {
                let pool = self.objects(&args["objects"]);
                Objects {
                    cards: pool.cards,
                    one: constant_one(&args["count"]) || pool.one,
                }
            }
            "Matching" | "InZone" => self.objects(&args["objects"]),
            "Observed" | "Selected" => args
                .as_u64()
                .and_then(|result| self.results.get(&result))
                .map(|receipt| receipt.selected)
                .unwrap_or_default(),
            "Transition" => self.transition(args),
            "Union" => {
                let sets = args.as_array().map(Vec::as_slice).unwrap_or_default();
                Objects {
                    cards: !sets.is_empty() && sets.iter().all(|set| self.objects(set).cards),
                    one: sets.len() == 1 && self.objects(&sets[0]).one,
                }
            }
            _ => Objects::default(),
        }
    }

    fn selection(&mut self, step: &Value) {
        let pool = self.objects(&step["objects"]);
        let chooser = &step["chooser"];
        let single_chooser = *chooser == "Chance" || kind(&chooser["Players"]) == "One";
        let Some(binding) = step["binding"].as_u64() else {
            return;
        };
        let objects = Objects {
            cards: pool.cards,
            one: pool.one || one(&step["count"]) && single_chooser,
        };
        self.prepared.insert(binding, objects);
    }

    fn receipt(&self, operation: &Value) -> Receipt {
        let args = &operation["args"];
        let mut receipt = Receipt::default();
        match kind(operation) {
            "WithSelections" => {
                let mut scope = self.clone();
                for step in args["steps"].as_array().into_iter().flatten() {
                    scope.selection(step);
                }
                return scope.receipt(&args["action"]);
            }
            "Move" => {
                let input = self.objects(&args["objects"]);
                receipt.before = input;
                receipt.after = Objects {
                    cards: input.cards && args["destination"].get("Battlefield").is_none(),
                    one: input.cards && input.one,
                };
            }
            "Destroy" => receipt.before = self.objects(&args["objects"]),
            "Sacrifice" => {
                let input = self.objects(&args["objects"]);
                let chosen = kind(&args["players"]) == "One" && one(&args["choose"]);
                receipt.before = Objects {
                    cards: input.cards,
                    one: input.one || chosen,
                };
            }
            "ChooseObjects" => {
                let input = self.objects(&args["objects"]);
                receipt.selected = Objects {
                    cards: input.cards,
                    one: input.one || one(&args["count"]),
                };
            }
            "LookAt" | "Reveal" | "NoteObjects" => {
                receipt.selected = self.objects(&args["objects"]);
            }
            "Search" => {
                let choices = args["choices"].as_array().map(Vec::as_slice);
                receipt.selected = Objects {
                    cards: true,
                    one: matches!(choices, Some([choice]) if one(&choice["count"])),
                };
            }
            // A requested mill or discard of one can be replaced by several cards.
            "Mill" | "Discard" | "DiscardObjects" => {
                receipt.before.cards = true;
                receipt.after.cards = true;
            }
            _ => {}
        }
        receipt
    }

    fn target(&mut self, spec: &Value) {
        let (Some(slot), Some(count)) = (spec["slot"].as_u64(), spec.get("count")) else {
            return;
        };
        let domain = &spec["kind"]["Object"];
        let battlefield = domain["zones"]
            .as_array()
            .is_some_and(|zones| zones.iter().any(|zone| zone == "Battlefield"));
        let objects = Objects {
            cards: domain["kind"] == "Card" && !battlefield,
            one: one(count),
        };
        self.targets.insert(slot, objects);
    }
}

fn is_target_spec(node: &Value) -> bool {
    ["slot", "count", "constraints", "distribute"]
        .iter()
        .all(|key| node.get(key).is_some())
}

/// The test a count above zero spells.
static ABOVE_ZERO: std::sync::LazyLock<Value> = std::sync::LazyLock::new(
    || node!({"kind":"Compare","args":{"comparison":"Greater","value":{"kind":"Constant","args":0}}}),
);

/// The one-card spelling of a proven singleton test or measure, or the counted
/// spelling it came from.
fn rewritten(node: &Value, scope: &Frame, lower: bool) -> Option<Value> {
    let args = &node["args"];
    let receipt = |object: &Value| node!({"kind":"Result","args":{"result":object["result"],"phase":object["phase"],"index":0}});
    let moved = |object: &Value| node!({"kind":"Transition","args":{"result":object["result"],"phase":object["phase"]}});
    match kind(node) {
        "CreateContinuousEffect" => play_while_controlled(node, scope, lower),
        "Compare" if lower && args["test"] == *ABOVE_ZERO => {
            let counted = &args["left"]["args"];
            let any = node!({"kind":"Any"});
            let (set, filter) = if kind(counted) == "Matching" {
                (&counted["args"]["objects"], &counted["args"]["filter"])
            } else {
                (counted, &any)
            };
            (kind(&args["left"]) == "CountObjects"
                && kind(set) == "Transition"
                && scope.transition(&set["args"]).one)
                .then(|| {
                    node!({"kind":"ObjectMatches","args":{"object":receipt(&set["args"]),
                        "filter":filter}})
                })
        }
        "Aggregate" if lower && args["aggregation"] == "Sum" => {
            let set = &args["objects"];
            if kind(set) == "CostObjects" && scope.activation_cards.contains(set) {
                return cost_measure(node, set, true);
            }
            (kind(set) == "Transition" && scope.transition(&set["args"]).one).then(|| {
                node!({"kind":"ObjectProperty","args":{"object":receipt(&set["args"]),
                    "property":args["property"],"information":"CurrentOrLastKnown"}})
            })
        }
        "ObjectMatches" | "ObjectProperty" if !lower => {
            let object = &args["object"];
            if kind(node) == "ObjectProperty"
                && kind(object) == "Query"
                && object["args"]["index"] == 0
                && scope.activation_cards.contains(&object["args"]["objects"])
            {
                return cost_measure(node, &object["args"]["objects"], false);
            }
            let proven = kind(object) == "Result"
                && object["args"]["index"] == 0
                && scope.transition(&object["args"]).one;
            if !proven {
                return None;
            }
            Some(if kind(node) == "ObjectMatches" {
                let objects = moved(&object["args"]);
                let counted = if args["filter"] == node!({"kind":"Any"}) {
                    objects
                } else {
                    node!({"kind":"Matching","args":{"objects":objects,"filter":args["filter"]}})
                };
                node!({"kind":"Compare","args":{"left":{"kind":"CountObjects","args":counted},"test":*ABOVE_ZERO}})
            } else if args["information"] == "CurrentOrLastKnown" {
                node!({"kind":"Aggregate","args":{"objects":moved(&object["args"]),
                    "property":args["property"],"aggregation":"Sum"}})
            } else {
                return None;
            })
        }
        _ => None,
    }
}

// A permission to play the card this source exiled while still controlling
// the source can name one proved move receipt in either representation.
fn play_while_controlled(node: &Value, scope: &Frame, lower: bool) -> Option<Value> {
    let args = &node["args"];
    let lifetime = &args["duration"]["WhileControlled"];
    let [change] = args["changes"].as_array()?.as_slice() else {
        return None;
    };
    let permission = change["args"].get("PlayPermission")?;
    let cards = &permission["cards"];
    if kind(change) != "PlayerRule"
        || lifetime["player"] != node!({"kind":"AbilityController"})
        || lifetime["object"] != node!({"kind":"Source"})
        || permission["origins"] != node!(["Exile"])
        || permission["action"] != "Either"
        || !permission["terms"].is_null()
        || !permission["cast_effects"].is_null()
        || !permission["counter_payment"].is_null()
    {
        return None;
    }
    let changed = if lower {
        let card = &cards["args"];
        if kind(cards) != "One" || kind(card) != "Result" || card["args"]["index"] != 0 {
            return None;
        }
        let result = &card["args"];
        (result["phase"] == "After" && scope.transition(result).one).then(|| {
            node!({"kind":"Transition","args":{"result":result["result"],"phase":result["phase"]}})
        })?
    } else {
        let result = &cards["args"];
        (kind(cards) == "Transition" && result["phase"] == "After" && scope.transition(result).one)
            .then(|| {
                node!({"kind":"One","args":{"kind":"Result","args":{
                    "result":result["result"],"phase":result["phase"],"index":0
                }}})
            })?
    };
    let mut changed_rule = node.clone();
    changed_rule["args"]["changes"][0]["args"]["PlayPermission"]["cards"] = changed;
    Some(changed_rule)
}

/// These are exact one-object exile payments, not an effect's requested amount.
/// Decode losslessly so a malformed cost cannot supply a normalization proof.
fn activation_cards(node: &Value) -> Vec<Value> {
    use crate::model::{cost_history, ir::*};
    let raw = &node["args"]["cost"];
    if crate::functions::branch_bounds(raw).is_err() {
        return Vec::new();
    }
    let Ok(cost) = crate::model::value::from_value::<Cost>(&raw) else {
        return Vec::new();
    };
    if crate::model::value::to_value(&cost).ok().as_ref() != Some(raw) {
        return Vec::new();
    }
    cost.parts
        .iter()
        .enumerate()
        .filter_map(|(index, _)| {
            let component = vec![u32::try_from(index).ok()?];
            let part = cost_history::component(&cost, &component)?;
            (cost_history::exact_count(part) == Some(1)
                && matches!(
                    part,
                    CostPart::Move {
                        destination: MovementDestination::Exile { .. },
                        ..
                    }
                ))
            .then(|| {
                node!({"kind":"CostObjects","args":{
                    "payment":"Activation","component":component,"view":"Performed","phase":"After"
                }})
            })
        })
        .collect()
}

fn cost_measure(node: &Value, objects: &Value, lower: bool) -> Option<Value> {
    crate::functions::branch_bounds(node).ok()?;
    let expr: crate::model::ir::Expr = crate::model::value::from_value(node).ok()?;
    if crate::model::value::to_value(&expr).ok().as_ref() != Some(node) {
        return None;
    }
    let property = &node["args"]["property"];
    if lower {
        Some(node!({"kind":"ObjectProperty","args":{
            "object":{"kind":"Query","args":{"objects":objects,"index":0}},
            "property":property,"information":"CurrentOrLastKnown"
        }}))
    } else if node["args"]["information"] == "CurrentOrLastKnown" {
        Some(node!({"kind":"Aggregate","args":{
            "objects":objects,"property":property,"aggregation":"Sum"
        }}))
    } else {
        None
    }
}

struct Pass {
    scope: Frame,
    frames: Vec<Frame>,
    lower: bool,
    changed: bool,
}

impl Pass {
    fn push(&mut self, captures: bool) {
        let mut next = if captures {
            self.scope.clone()
        } else {
            Frame::default()
        };
        next.written.clear();
        self.frames.push(std::mem::replace(&mut self.scope, next));
    }

    fn pop(&mut self) -> Frame {
        let outer = self.frames.pop().unwrap_or_default();
        std::mem::replace(&mut self.scope, outer)
    }

    fn branch(&mut self, body: Option<&mut Value>) {
        if let Some(body) = body {
            self.push(true);
            self.walk(body);
            self.pop();
        }
    }

    fn children(&mut self, node: &mut Value) {
        if let Value::Object(fields) = node {
            fields.values_mut().for_each(|value| self.walk(value));
        }
    }

    fn walk(&mut self, node: &mut Value) {
        match node {
            Value::Array(items) => items.iter_mut().for_each(|item| self.walk(item)),
            Value::Object(_) => self.object(node),
            _ => return,
        }
        if let Some(new) = rewritten(node, &self.scope, self.lower) {
            *node = new;
            self.changed = true;
        }
    }

    fn object(&mut self, node: &mut Value) {
        if is_ability(node) || is_mode(node) {
            self.push(is_mode(node));
            if kind(node) == "Activated" {
                let cards = activation_cards(node);
                if let Some(args) = node.get_mut("args").and_then(Value::as_object_mut) {
                    for (field, value) in args {
                        self.scope.activation_cards = if field == "body" {
                            cards.clone()
                        } else {
                            Vec::new()
                        };
                        self.walk(value);
                    }
                }
            } else {
                self.children(node);
            }
            self.pop();
            return;
        }
        if is_target_spec(node) {
            self.scope.target(node);
        }
        let name = kind(node).to_owned();
        match name.as_str() {
            "If" => {
                if let Some(condition) = node.pointer_mut("/args/condition") {
                    self.walk(condition);
                }
                self.branch(node.pointer_mut("/args/then"));
                self.branch(node.pointer_mut("/args/otherwise"));
            }
            "ChooseOne" => {
                for key in ["decider", "offered"] {
                    if let Some(value) = node.pointer_mut(&format!("/args/{key}")) {
                        self.walk(value);
                    }
                }
                let options = node
                    .pointer_mut("/args/options")
                    .and_then(Value::as_array_mut);
                for option in options.into_iter().flatten() {
                    self.branch(Some(option));
                }
            }
            looped if LOOPS.contains(&looped) => {
                self.push(true);
                self.children(node);
                let body = self.pop();
                if looped != "RepeatableWithLimit" {
                    for id in body.written {
                        let mut receipt = body.results.get(&id).copied().unwrap_or_default();
                        receipt.before.one = false;
                        receipt.after.one = false;
                        receipt.selected.one = false;
                        self.scope.results.insert(id, receipt);
                        self.scope.written.insert(id);
                    }
                }
            }
            "Effect" if node["args"].get("operation").is_some() => {
                self.children(node);
                let args = &node["args"];
                if let Some(result) = args["result"].as_u64() {
                    let receipt = self.scope.receipt(&args["operation"]);
                    self.scope.written.insert(result);
                    self.scope.results.insert(result, receipt);
                }
            }
            closure if CLOSURES.contains(&closure) => {
                self.push(true);
                if closure == "WithSelections" {
                    let steps = node["args"]["steps"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    steps.iter().for_each(|step| self.scope.selection(step));
                }
                self.children(node);
                self.pop();
            }
            _ => self.children(node),
        }
    }
}

fn run(abilities: &mut Value, lower: bool) -> bool {
    let mut pass = Pass {
        scope: Frame::default(),
        frames: Vec::new(),
        lower,
        changed: false,
    };
    pass.walk(abilities);
    pass.changed
}

/// Name each proven one-card receipt's test and measure by that card.
pub(super) fn lower(abilities: &mut Value) -> bool {
    run(abilities, true)
}

/// The counted spelling of each proven one-card test and measure. Whether any changed.
pub(super) fn surface(abilities: &mut Value) -> bool {
    run(abilities, false)
}

#[cfg(test)]
#[path = "single_receipts_tests.rs"]
mod tests;
