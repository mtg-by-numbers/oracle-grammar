//! Choice bounds, result identity and trigger scope in reports #160–172.
use super::reported_reader_corrections::{found, read};
use super::{node, printed_types};

#[test]
fn each_player_chooses_only_from_their_own_graveyard() {
    let a = read(
        "Grave Sifter",
        "Creature — Elemental Beast",
        "{5}{G}",
        "When this creature enters, each player chooses a creature type and returns any number of cards of that type from their graveyard to their hand.",
    );
    let loops = found(&a, "ForEachPlayer");
    assert_eq!(loops.len(), 2);
    let choice = found(loops[1], "ChooseObjects")[0];
    let player = node!({"kind":"Bound", "args":loops[1]["binding"]});
    assert_eq!(choice["player"], player);
    let zone = found(choice, "Zone")[0];
    assert_eq!(
        zone["scope"],
        node!({"Players":{"zone":"Graveyard","players":{"kind":"One","args":player}}})
    );
    assert_eq!(found(zone, "ChosenBy")[0]["player"], player);
    assert_eq!(
        found(loops[1], "Selected")[0],
        &found(loops[1], "Effect")[0]["result"]
    );
}

#[test]
fn lesser_mana_value_excludes_ties_in_the_same_exile_batch() {
    let a = read(
        "Triple Triad",
        "Enchantment",
        "{3}{R}{R}{R}",
        "At the beginning of your upkeep, each player exiles the top card of their library. Until end of turn, you may play the card you own exiled this way and each other card exiled this way with lesser mana value than it without paying their mana costs.",
    );
    let permissions = found(&a, "PlayPermission");
    assert_eq!(permissions.len(), 2);
    let other = &permissions[1]["cards"];
    let test = found(other, "Compare")[0];
    assert_eq!(test["comparison"], "Less");
    let threshold = found(test, "Aggregate")[0];
    assert_eq!(threshold["objects"], permissions[0]["cards"]);
    assert_eq!(threshold["property"], "ManaValue");
    assert_eq!(
        found(other, "Transition")[0],
        &node!({"result":found(&a,"Effect")[0]["result"],"phase":"After"})
    );
}

#[test]
fn one_or_more_colors_includes_one_and_still_excludes_x() {
    let a = read(
        "Titans' Nest",
        "Enchantment",
        "{1}{B}{G}{U}",
        "Exile a card from your graveyard: Add {C}. Spend this mana only to cast a spell that's one or more colors without {X} in its mana cost.",
    );
    let restriction = found(&a, "CastSpell")[0];
    let count = found(restriction, "Property")[0];
    assert_eq!(count["property"], "ColorCount");
    assert_eq!(
        found(count, "Compare")[0],
        &node!({"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}})
    );
    assert_eq!(
        found(restriction, "Not")[0],
        &node!({"kind":"State","args":"HasX"})
    );
}

#[test]
fn a_chosen_type_restricts_only_the_written_spell_and_source_kinds() {
    for (name, text, creature) in [
        (
            "Eclipsed Realms",
            "{T}: Add one mana of any color. Spend this mana only to cast a spell of the chosen type or activate an ability of a source of the chosen type.",
            false,
        ),
        (
            "Secluded Courtyard",
            "{T}: Add one mana of any color. Spend this mana only to cast a creature spell of the chosen type or activate an ability of a creature source of the chosen type.",
            true,
        ),
    ] {
        let a = read(name, "Land", "", text);
        let spells = found(&a, "CastSpell")[0];
        assert_eq!(&found(&a, "ActivateAbility")[0]["sources"], spells);
        let chosen = node!({"kind":"Chosen","args":"CreatureType"});
        if creature {
            assert_eq!(
                spells,
                &node!({"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},chosen]})
            );
        } else {
            assert_eq!(spells, &chosen);
        }
    }
}

#[test]
fn the_target_can_discard_fewer_than_x_and_draws_for_actual_discards() {
    let mut a = read(
        "Mishra's Command",
        "Sorcery",
        "{X}{R}",
        "Choose two —\n• Choose target player. They may discard up to X cards. Then they draw a card for each card discarded this way.\n• This spell deals X damage to target creature.\n• This spell deals X damage to target planeswalker.\n• Target creature gets +X/+0 and gains haste until end of turn.",
    );
    let mode = &mut a[0]["args"]["announcement"]["modes"]["options"][0];
    let target = node!({"kind":"Target","args":{"slot":mode["announcement"]["targets"][0]["slot"],"index":0}});
    let optional = found(mode, "Optional")[0];
    assert_eq!(optional["decider"], target);
    let choice = found(optional, "ChooseObjects")[0];
    assert_eq!(choice["player"], target);
    assert_eq!(choice["count"], node!({"UpTo":{"kind":"AnnouncedX"}}));
    let hand = &choice["objects"]["args"]["scope"]["Players"];
    assert_eq!(hand["zone"], "Hand");
    assert_eq!(hand["players"], node!({"kind":"One","args":target}));
    let effects = found(optional, "Effect");
    assert_eq!(
        found(optional, "DiscardObjects")[0]["objects"],
        node!({"kind":"Selected","args":effects[0]["result"]})
    );
    let draw = found(&mode["body"]["instructions"][1], "Draw")[0];
    assert_eq!(draw["players"], hand["players"]);
    assert_eq!(
        found(draw, "CountObjects")[0],
        &node!({"kind":"Transition","args":{"result":effects[1]["result"],"phase":"Before"}})
    );

    let steps = &mut mode["body"]["instructions"][0]["args"]["body"]["instructions"];
    steps[0]["args"]["operation"]["args"]["count"]["UpTo"] = node!({"kind":"Constant","args":3});
    let text = printed_types(&a, &["Sorcery"]);
    assert!(
        text.contains("They may discard up to three cards."),
        "{text}"
    );
}

#[test]
fn neither_attacked_nor_came_under_your_control() {
    let a = read(
        "Mad Dog",
        "Creature — Dog",
        "{1}{R}",
        "At the beginning of your end step, if this creature didn't attack or come under your control this turn, sacrifice it.",
    );
    let condition = found(&a, "ObjectMatches")[0];
    assert_eq!(condition["object"]["kind"], "Source");
    let filter = &condition["filter"];
    assert_eq!(filter["kind"], "AllOf");
    assert_eq!(filter["args"].as_array().unwrap().len(), 2);
    let history = found(filter, "Condition")[0];
    assert_eq!(history["kind"], "Not");
    assert_eq!(
        found(history, "EventHistory")[0]["event"]["Object"]["event"],
        "Attacks"
    );
    let arrival = found(filter, "Not")
        .into_iter()
        .find(|v| v["kind"] == "AllOf")
        .unwrap();
    assert_eq!(
        found(arrival, "ControlledBy")[0]["args"]["kind"],
        "AbilityController"
    );
    assert_eq!(
        found(arrival, "Not")[0],
        &node!({"kind":"State","args":"ControlledSinceTurnBegan"})
    );
}

#[test]
fn that_permanent_measures_the_arrival_after_the_reveal() {
    let a = read(
        "Jhoira, Weatherlight Corsair",
        "Legendary Creature — Human Pirate",
        "{4}{B}{B}",
        "Whenever Jhoira enters or attacks, target opponent reveals cards from the top of their library until they reveal a historic permanent card. You put that card onto the battlefield under your control and lose life equal to that permanent's mana value. That player puts the rest of the revealed cards on the bottom of their library in a random order. (Artifacts, legendaries, and Sagas are historic.)",
    );
    let effects = found(&a, "Effect");
    assert_eq!(effects[0]["operation"]["kind"], "RevealUntil");
    let movement = found(effects[1], "Move")[0];
    assert_eq!(found(movement, "Observed")[0], &effects[0]["result"]);
    assert!(movement["destination"]["Battlefield"].is_object());
    assert_eq!(
        found(&a, "LoseLife")[0]["amount"],
        node!({"kind":"ObjectProperty","args":{
            "object":{"kind":"Result","args":{"result":effects[1]["result"],"phase":"After","index":0}},
            "property":"ManaValue","information":"CurrentOrLastKnown"
        }})
    );
}

#[test]
fn both_die_rows_wait_for_any_end_step_and_track_their_own_exiles() {
    let a = read(
        "Lae'zel's Acrobatics",
        "Instant",
        "{3}{W}",
        "Exile all nontoken creatures you control, then roll a d20.\n1—9 | Return those cards to the battlefield under their owner's control at the beginning of the next end step.\n10—20 | Return those cards to the battlefield under their owner's control, then exile them again. Return those cards to the battlefield under their owner's control at the beginning of the next end step.",
    );
    let exiles: Vec<_> = found(&a, "Effect")
        .into_iter()
        .filter(|e| e["operation"]["args"]["destination"]["Exile"].is_object())
        .collect();
    let delayed = found(&a, "CreateDelayedTrigger");
    assert_eq!(exiles.len(), 2);
    assert_eq!(delayed.len(), 2);
    for (trigger, exile) in delayed.into_iter().zip(exiles) {
        assert_eq!(
            trigger["event"],
            node!({"Turn":{"point":"EndStepBegins","players":{"kind":"All"}}})
        );
        assert_eq!(
            found(trigger, "Transition")[0],
            &node!({"result":exile["result"],"phase":"After"})
        );
    }
}

#[test]
fn combat_end_is_the_trigger_time_and_only_an_explicit_turn_limits_it() {
    let arthur = read(
        "Arthur, Marigold Knight",
        "Legendary Creature — Mouse Knight",
        "{2}{U}{R}{W}",
        "Haste\nWhenever Arthur and at least one other creature attack, look at the top six cards of your library. You may put a creature card from among them onto the battlefield tapped and attacking. Put the rest on the bottom of your library in a random order. Return that creature to its owner's hand at end of combat.",
    );
    let shredder = read(
        "Shredder, Shadow Master",
        "Legendary Creature — Human Ninja",
        "{3}{B}{B}",
        "Whenever Shredder attacks a player, for each other opponent, create a token that's a copy of Shredder tapped and attacking that player, except it isn't legendary. Sacrifice those tokens at end of combat.",
    );
    let breath = read(
        "Venomous Breath",
        "Instant",
        "{3}{G}",
        "Choose target creature. At this turn's next end of combat, destroy all creatures that blocked or were blocked by it this turn.",
    );
    for a in [&arthur, &shredder, &breath] {
        let trigger = found(a, "CreateDelayedTrigger")[0];
        assert_eq!(
            trigger["event"],
            node!({"Turn":{"point":"CombatEnds","players":{"kind":"All"}}})
        );
        assert_eq!(trigger["start"], "Immediately");
    }
    for a in [&arthur, &shredder] {
        assert!(found(a, "CreateDelayedTrigger")[0]["expires"].is_null());
    }
    assert_eq!(
        found(&breath, "CreateDelayedTrigger")[0]["expires"],
        "EndOfTurn"
    );
}

#[test]
fn the_granted_payment_and_sacrifice_name_the_same_holder() {
    let text = "Enchant artifact\nEnchanted artifact has \"At the beginning of your upkeep, sacrifice this artifact unless you pay its mana cost.\"";
    let mut a = read("Disruption Aura", "Enchantment — Aura", "{2}{U}", text);
    let grant = found(&a, "GrantAbility")[0];
    let cost = found(grant, "ManaCostOf")[0];
    assert_eq!(cost, &node!({"kind":"Source"}));
    assert_eq!(&found(grant, "Sacrifice")[0]["objects"]["args"], cost);
    assert_eq!(found(&a, "AttachedTo").len(), 1);
    assert_eq!(printed_types(&a, &["Enchantment"]), text);

    a[0]["args"]["hosts"]["Permanents"]["args"] = node!("Creature");
    assert_eq!(
        printed_types(&a, &["Enchantment"]),
        "Enchant creature\nEnchanted creature has \"At the beginning of your upkeep, sacrifice this creature unless you pay its mana cost.\""
    );
}

#[test]
fn naming_a_defender_keeps_the_minimum_attacker_requirement() {
    let mut a = read(
        "Trove of Temptation",
        "Enchantment",
        "{3}{R}",
        "Each opponent must attack you or a planeswalker you control with at least one creature each combat if able.",
    );
    let requirement = found(&a, "MustAttack")[0];
    assert_eq!(
        requirement["defenders"],
        node!({"PlayersAndPlaneswalkers":{"kind":"One","args":{"kind":"AbilityController"}}})
    );
    assert_eq!(
        requirement["attackers"],
        node!({"kind":"CardType","args":"Creature"})
    );
    assert_eq!(
        requirement["count"],
        node!(["GreaterOrEqual",{"kind":"Constant","args":1}])
    );
    let rule = &mut a[0]["args"]["changes"][0]["args"]["MustAttack"];
    rule["attackers"]["args"] = node!("Artifact");
    assert_eq!(
        printed_types(&a, &["Enchantment"]),
        "Each opponent must attack you or a planeswalker you control with at least one artifact each combat if able."
    );
}

#[test]
fn the_delayed_exile_follows_the_conditional_battlefield_arrival() {
    let name = "Vindictive Triumph";
    let source = "Exile target creature or planeswalker. If that permanent's mana value was 3 or less, return it to the battlefield tapped under your control. Exile it at the beginning of the next end step.";
    let mut a = read(name, "Instant", "{W}{B}{B}", source);
    let engine = crate::test_support::engine();
    let trail = engine.trail_of(name, &a, source).unwrap().unwrap();
    assert_eq!(
        engine.print_trail(name, &a, &trail).unwrap().as_deref(),
        Some(source)
    );
    let steps = &mut a[0]["args"]["body"]["instructions"];
    assert_eq!(steps.as_array().unwrap().len(), 2);
    let branch = &steps[1]["args"]["then"]["instructions"];
    assert_eq!(branch.as_array().unwrap().len(), 2);
    let returned = found(&branch[0], "Move")[0];
    assert_eq!(
        found(returned, "Transition")[0],
        &node!({"result":steps[0]["args"]["result"],"phase":"After"})
    );
    assert_eq!(
        returned["destination"]["Battlefield"]["arrival"]["tapped"],
        true
    );
    let trigger = found(&branch[1], "CreateDelayedTrigger")[0];
    let exile = found(trigger, "Move")[0];
    assert!(exile["destination"]["Exile"].is_object());
    assert_eq!(
        exile["objects"],
        node!({"kind":"One","args":{"kind":"Result","args":{"result":branch[0]["args"]["result"],"phase":"After","index":0}}})
    );
    let condition = &mut steps[1]["args"]["condition"]["args"];
    condition["filter"]["args"]["test"]["args"]["value"]["args"] = node!(4);
    let text = printed_types(&a, &["Instant"]);
    assert!(text.contains("4 or less"), "{text}");
}

#[test]
fn the_aura_itself_has_umbra_armor_when_the_creature_is_unrestricted() {
    let a = read(
        "Dog Umbra",
        "Enchantment — Aura",
        "{1}{W}",
        "Flash\nEnchant creature\nAs long as another player controls enchanted creature, it can't attack or block. Otherwise, this Aura has umbra armor. (If enchanted creature would be destroyed, instead remove all damage from it and destroy this Aura.)",
    );
    let conditional = found(&a, "Conditional")[0];
    let creature = &conditional["then"][0]["args"];
    let aura = &conditional["otherwise"][0]["args"];
    assert_eq!(
        creature["affected"]["Objects"]["args"],
        node!({"kind":"AttachedTo","args":{"kind":"Source"}})
    );
    assert_eq!(
        aura["affected"]["Objects"],
        node!({"kind":"One","args":{"kind":"Source"}})
    );
    assert_eq!(found(aura, "Mechanic")[0]["mechanic"], "UmbraArmor");
}

#[test]
fn a_delayed_draw_is_independent_of_a_conditional_return() {
    let a = read(
        "Return example",
        "Instant",
        "{W}",
        "Exile target creature. If that permanent's mana value was 3 or less, return it to the battlefield tapped under your control. Draw a card at the beginning of the next end step.",
    );
    let steps = &a[0]["args"]["body"]["instructions"];
    assert_eq!(steps.as_array().unwrap().len(), 3);
    assert!(found(&steps[1], "CreateDelayedTrigger").is_empty());
    assert_eq!(found(&steps[2], "CreateDelayedTrigger").len(), 1);
    assert_eq!(found(&steps[2], "Draw").len(), 1);
}
