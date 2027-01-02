//! Foretell, players, timing, doubling, repeated costs and copy types (#176–181).
use super::reported_reader_corrections::{exported, found, read};
use super::{node, printed_types, validate_abilities};

#[test]
fn foretold_history_and_having_foretell_are_independent() {
    let a = read(
        "Niko Defies Destiny",
        "Enchantment — Saga",
        "{1}{W}{U}",
        "I — You gain 2 life for each foretold card you own in exile.\nII — Add {W}{U}. Spend this mana only to foretell cards or cast spells that have foretell.\nIII — Return target card with foretell from your graveyard to your hand.",
    );
    let chapters = found(&a, "chapters")[0];
    assert_eq!(found(&chapters[0], "State")[0], "Foretold");
    let keyword = node!({"kind":"HasKeywordFamily","args":"Foretell"});
    assert_eq!(
        found(&chapters[1], "AddMana")[0]["restriction"],
        node!({"Either":[{"Purpose":"Foretell"},{"CastSpell":keyword}]})
    );
    assert_eq!(found(&chapters[2], "HasKeywordFamily")[0], "Foretell");
}

#[test]
fn controller_can_take_damage_in_place_of_the_targeted_creature() {
    let a = read(
        "Craig Boone, Novac Guard",
        "Legendary Creature — Human Soldier",
        "{1}{R}{W}",
        "One for My Baby — Whenever you attack with two or more creatures, put two quest counters on Craig Boone. When you do, Craig Boone deals damage equal to the number of quest counters on it to up to one target creature unless that creature's controller has Craig Boone deal that much damage to them.",
    );
    let trigger = found(&a, "ReflexiveTrigger")[0];
    let target = &trigger["announcement"]["targets"][0];
    assert_eq!(
        target["count"],
        node!({"UpTo":{"kind":"Constant","args":1}})
    );
    let steps = &trigger["body"]["instructions"];
    let pay = found(&steps[0], "PayCost")[0];
    let controller = node!({"kind":"ControllerOf","args":{"kind":"Target","args":{"slot":target["slot"],"index":0}}});
    assert_eq!(pay["player"], controller);
    let action = found(pay, "PlayerAction")[0];
    assert_eq!(action["player"], controller);
    let accepted = found(action, "DealDamage")[0];
    assert_eq!(
        accepted["recipients"],
        node!({"kind":"Players","args":{"kind":"One","args":controller}})
    );
    let declined = found(&steps[1], "If")[0];
    assert_eq!(
        declined["condition"],
        node!({"kind":"Not","args":{"kind":"PaymentChosen","args":steps[0]["args"]["result"]}})
    );
    let hit = found(&declined["then"], "DealDamage")[0];
    assert_eq!(
        hit["recipients"],
        node!({"kind":"Objects","args":{"kind":"Targets","args":target["slot"]}})
    );
    assert_eq!(hit["source"], accepted["source"]);
    assert_eq!(hit["amount"], accepted["amount"]);

    let rig = read(
        "Laccolith Rig",
        "Enchantment — Aura",
        "{R}",
        "Enchant creature\nWhenever enchanted creature becomes blocked, you may have it deal damage equal to its power to target creature. If you do, the first creature assigns no combat damage this turn.",
    );
    let action = found(&rig, "PlayerAction")[0];
    assert_eq!(action["player"]["kind"], "AbilityController");
    assert_eq!(
        found(action, "DealDamage")[0]["recipients"]["kind"],
        "Objects"
    );
}

#[test]
fn additional_upkeeps_this_turn_cannot_trigger_the_delayed_draw() {
    for reminder in [
        "",
        " (This spell works on creatures that can't be blocked.)",
    ] {
        let text = format!(
            "Cast this spell only during the declare blockers step.\nTarget unblocked attacking creature becomes blocked.{reminder}\nDraw a card at the beginning of the next turn's upkeep."
        );
        let a = read("Dazzling Beauty", "Instant", "{2}{W}", &text);
        let delay = found(&a, "CreateDelayedTrigger")[0];
        assert_eq!(delay["start"], "NextTurn");
        assert_eq!(delay["event"]["Turn"]["point"], "UpkeepBegins");
        assert_eq!(delay["event"]["Turn"]["players"]["kind"], "All");
        assert_eq!(
            found(delay, "Draw")[0]["amount"],
            node!({"kind":"Constant","args":1})
        );
    }
}

#[test]
fn signed_doubling_is_distinct_from_a_calculated_power_bonus() {
    let mut fury = read(
        "Unleash Fury",
        "Instant",
        "{1}{R}",
        "Double the power of target creature until end of turn.",
    );
    let rush = read(
        "Rush of Blood",
        "Instant",
        "{2}{R}",
        "Target creature gets +X/+0 until end of turn, where X is its power.",
    );
    assert_eq!(
        fury[0]["args"]["announcement"],
        rush[0]["args"]["announcement"]
    );
    let effect = found(&fury, "CreateContinuousEffect")[0];
    assert_eq!(effect["evaluation"], "Snapshot");
    assert_eq!(
        effect["affected"],
        found(&rush, "CreateContinuousEffect")[0]["affected"]
    );
    assert_eq!(
        effect["changes"],
        node!([{"kind":"DoubleStats","args":{"stats":"Power","times":{"kind":"Constant","args":1}}}])
    );
    let bonus = found(&rush, "Pump")[0];
    assert_eq!(bonus["power"]["args"]["property"], "Power");
    assert_eq!(bonus["toughness"], node!({"kind":"Constant","args":0}));
    let change =
        &mut fury[0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["changes"][0];
    change["args"]["stats"] = node!("PowerAndToughness");
    assert!(printed_types(&fury, &["Instant"]).contains("power and toughness"));
}

#[test]
fn schema_247_cannot_infer_doubling_from_an_old_bonus() {
    use crate::model::{ir, migrate, value};
    let name = "Rush of Blood";
    let (reading, context) = exported(
        name,
        "Instant",
        "{2}{R}",
        "Target creature gets +X/+0 until end of turn, where X is its power.",
    );
    let mut old = node!({
        "schema_version":247, "layout":"Card", "data":[], "faces":[{
            "schema_version":247, "name":name,
            "characteristics":value::to_value(&context.characteristics).unwrap(),
            "abilities":reading.abilities
        }]
    });
    let migrated = migrate::read_json(&old.to_string()).unwrap();
    old["schema_version"] = node!(ir::SCHEMA_VERSION);
    old["faces"][0]["schema_version"] = node!(ir::SCHEMA_VERSION);
    assert_eq!(value::to_value(migrated).unwrap(), old);
}

#[test]
fn repeated_doubling_keeps_its_count() {
    let mut a = read(
        "Exponential Growth",
        "Sorcery",
        "{X}{X}{G}{G}",
        "Until end of turn, double target creature's power X times.",
    );
    let change =
        &mut a[0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["changes"][0];
    assert_eq!(change["kind"], "DoubleStats");
    assert_eq!(change["args"]["stats"], "Power");
    assert_eq!(change["args"]["times"]["kind"], "AnnouncedX");
    change["args"]["times"] = node!({"kind":"Constant","args":-1});
    assert!(validate_abilities(&a).is_err());
}

#[test]
fn each_discard_has_its_own_payment_and_only_the_repeat_is_optional_by_default() {
    for (start, optional) in [("Discard", false), ("You may discard", true)] {
        let text = format!(
            "{start} a card at random. If you do, Kindle the Carnage deals damage equal to that card's mana value to each creature. You may repeat this process any number of times."
        );
        let a = read("Kindle the Carnage", "Sorcery", "{1}{R}{R}", &text);
        let steps = &found(&a, "Repeatable")[0]["instructions"];
        let receipt = &steps[0]["args"]["result"];
        let pay = found(&steps[0], "PayCost")[0];
        assert_eq!(pay["optional"], optional);
        assert_eq!(found(pay, "Discard")[0]["random"], true);
        let branch = found(&steps[1], "If")[0];
        assert_eq!(
            branch["condition"],
            node!({"kind":"PaymentChosen","args":receipt})
        );
        let body = &branch["then"]["instructions"];
        let amount = &found(&body[0], "DealDamage")[0]["amount"];
        assert_eq!(amount["args"]["property"], "ManaValue");
        assert_eq!(
            found(amount, "CostObjects")[0],
            &node!({"payment":{"Resolution":receipt},"component":[0],"view":"Inputs","phase":"Before"})
        );
        assert_eq!(body[1]["kind"], "Optional");
        assert_eq!(found(&body[1], "RepeatProcess").len(), 1);
        assert_eq!(found(&a, "Optional").len(), 1);
    }
}

#[test]
fn copy_replaces_creature_types_unless_the_text_retains_them() {
    let a = read(
        "The Eleventh Hour",
        "Enchantment — Saga",
        "{3}{U}",
        "I — Search your library for a Doctor card, reveal it, put it into your hand, then shuffle.\nII — Create a Food token and a 1/1 white Human creature token with \"Doctor spells you cast cost {1} less to cast.\"\nIII — Create a token that's a copy of target creature, except it's a legendary Alien named Prisoner Zero.",
    );
    let third = &found(&a, "chapters")[0][2];
    assert_eq!(
        found(third, "Copy")[0]["exceptions"],
        node!([
            {"kind":"AddSupertypes","args":["Legendary"]},
            {"kind":"Subtypes","args":{"Replace":{"Creature":["Alien"]}}},
            {"kind":"SetName","args":"Prisoner Zero"}
        ])
    );
    let kept = read(
        "Example",
        "Sorcery",
        "{U}",
        "Create a token that's a copy of target creature, except it's an Alien in addition to its other types.",
    );
    assert_eq!(found(&kept, "Subtypes")[0], &node!({"Add":["Alien"]}));
}

/// A copy exception that names a card type sets it: the copied ones do not stay (CR 205.1a).
#[test]
fn a_named_legendary_creature_copy_sets_its_card_type() {
    let abilities = read(
        "Nils, Borrowed Face",
        "Legendary Creature — Human",
        "{2}{U}{B}",
        "At the beginning of your first main phase, until your next turn, Nils becomes a copy of up to one target creature on the battlefield or creature card in a graveyard, except his name is Nils, Borrowed Face and he's a legendary Human Rogue creature.",
    );
    let copies = found(&abilities, "CopyOf");
    assert_eq!(copies.len(), 1);
    assert_eq!(
        copies[0]["exceptions"],
        node!([
            {"kind":"SetName","args":"Nils, Borrowed Face"},
            {"kind":"AddSupertypes","args":["Legendary"]},
            {"kind":"SetTypes","args":{"card_types":["Creature"],"subtypes":["Human","Rogue"]}},
            {"kind":"SetCardTypes","args":["Creature"]}
        ])
    );
}
