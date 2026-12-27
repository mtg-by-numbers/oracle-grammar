use super::*;

/// The exact text a lowered form prints along the derivation of `text`.
fn keyed(name: &str, abilities: &Value, types: &[String], text: &str) -> Option<String> {
    let key = engine()
        .derivation_of(name, abilities, text)
        .unwrap()
        .expect("the written text is reachable");
    engine().print_keyed(name, abilities, types, &key).unwrap()
}

fn only_reading(name: &str, text: &str) -> Value {
    let mut readings = engine().parse(name, text).unwrap().readings;
    assert_eq!(readings.len(), 1, "{text}");
    readings.remove(0)
}

/// A self-entry trigger may name its X as the entering event's subject's.
#[test]
fn a_self_entry_trigger_prints_its_subjects_cast_x() {
    let name = "Farmer Cotton";
    let text =
        "When Farmer Cotton enters, create X 1/1 white Halfling creature tokens and X Food tokens.";
    let source_x = node!({"kind": "CastX", "args": {"kind": "Source"}}).to_string();
    let subject_x = node!({"kind": "CastX", "args": {"kind": "EventSubject"}}).to_string();
    let written = only_reading(name, text).to_string();
    assert!(written.contains(&source_x), "{written}");
    let lowered: Value = serde_json::from_str(&written.replace(&source_x, &subject_x)).unwrap();
    let types = ["Creature".to_string()];
    assert_eq!(keyed(name, &lowered, &types, text).as_deref(), Some(text));
}

/// Triggers lowered apart join when one body names the dying source as the
/// event's subject and the other names it as the source.
#[test]
fn triggers_join_when_their_bodies_differ_only_in_how_they_name_the_source() {
    let name = "Pashalik Mons";
    let text = "Whenever Pashalik Mons or another Goblin you control dies, Pashalik Mons deals 1 damage to any target.";
    let trigger = |objects: Value, source: &str| {
        node!({"kind": "Triggered", "args": {
            "event": {"ZoneChange": {"objects": objects, "from": "Battlefield", "to": "Graveyard"}},
            "intervening_if": null, "limits": {"per_turn": null, "total": null},
            "resolution_exception": null,
            "announcement": {"targets": [{"slot": 0, "kind": "DamageRecipient",
                "count": {"Exactly": {"kind": "Constant", "args": 1}}, "filter": {"kind": "Any"},
                "players": null, "distribute": null, "constraints": [], "chooser": null}], "modes": null},
            "body": {"instructions": [{"kind": "Effect", "args": {"result": 0, "operation": {
                "kind": "DealDamage", "args": {"rider":null,"additional":[],"source": {"kind": source},
                "recipients": {"kind": "Targets", "args": 0},
                "amount": {"kind": "Constant", "args": 1}, "preventable": true}}}}]}}})
    };
    let itself = node!({"kind": "SameObject", "args": {"kind": "Source"}});
    let another = node!({"kind": "AllOf", "args": [
        {"kind": "Not", "args": itself},
        {"kind": "AllOf", "args": [{"kind": "Subtype", "args": "Goblin"},
            {"kind": "ControlledBy", "args": {"kind": "One", "args": {"kind": "AbilityController"}}}]}]});
    let lowered = node!([trigger(itself, "EventSubject"), trigger(another, "Source")]);
    let types = ["Creature".to_string()];
    assert_eq!(keyed(name, &lowered, &types, text).as_deref(), Some(text));
}

/// A player spared by a sacrifice of their choice or another cost prints once
/// as the one who loses life and once as the one who pays.
#[test]
fn a_sacrifice_or_other_cost_spares_the_player_as_written() {
    let name = "Tergrid's Lantern";
    for text in [
        "{T}: Target player loses 3 life unless they sacrifice a nonland permanent of their choice or discard a card.",
        "When this creature enters, target opponent loses 3 life unless they sacrifice a nonland permanent of their choice or discard a card.",
    ] {
        let reading = only_reading(name, text);
        assert_eq!(keyed(name, &reading, &[], text).as_deref(), Some(text));
    }
}

/// Triggers written one per event print split from the one trigger on either.
#[test]
fn triggers_written_per_event_print_split_from_the_trigger_on_either() {
    for (name, types, text) in [
        (
            "Necklace of Girion",
            "Artifact",
            "Whenever you cast a green spell and whenever a Forest you control enters, put a +1/+1 counter on target creature you control.",
        ),
        (
            "Perimeter Enforcer",
            "Creature",
            "Whenever another Detective you control enters and whenever a Detective you control is turned face up, this creature gets +1/+1 until end of turn.",
        ),
        (
            "Cryptid Inspector",
            "Creature",
            "Vigilance\nWhenever a face-down permanent you control enters and whenever this creature or another permanent you control is turned face up, put a +1/+1 counter on this creature.",
        ),
    ] {
        assert_prints_as_written(name, types, text);
    }
}

/// The only reading of `text` prints it back along its derivation, else
/// along its written order.
fn assert_prints_as_written(name: &str, types: &str, text: &str) {
    let reading = only_reading(name, text);
    let types: Vec<String> = types.split_whitespace().map(str::to_string).collect();
    if keyed(name, &reading, &types, text).as_deref() == Some(text) {
        return;
    }
    let trail = engine()
        .trail_of(name, &reading, text)
        .unwrap()
        .expect("the written order is reachable");
    let printed = engine().print_trail(name, &reading, &trail).unwrap();
    assert_eq!(printed.as_deref(), Some(text), "{name}");
}

/// A where-X may name a count of chosen objects or the varying part of a sum.
#[test]
fn where_x_names_a_chosen_count_or_the_part_of_a_sum() {
    for (name, types, text) in [
        (
            "An-Havva Inn",
            "Sorcery",
            "You gain X plus 1 life, where X is the number of green creatures on the battlefield.",
        ),
        (
            "Hellfire",
            "Sorcery",
            "Destroy all nonblack creatures. Hellfire deals X plus 3 damage to you, where X is the number of creatures that died this way.",
        ),
        (
            "Uncle's Musings",
            "Sorcery",
            "Converge — Return up to X permanent cards from your graveyard to your hand, where X is the number of colors of mana spent to cast this spell.\nExile Uncle's Musings.",
        ),
    ] {
        assert_prints_as_written(name, types, text);
    }
}

/// A later use of a triggering object may name it by its subtype.
#[test]
fn a_triggering_object_is_named_by_its_subtype() {
    for (name, types, text) in [
        (
            "Spined Sliver",
            "Creature",
            "Whenever a Sliver becomes blocked, that Sliver gets +1/+1 until end of turn for each creature blocking it.",
        ),
        (
            "Captain America, Team Leader",
            "Creature",
            "Whenever another Hero you control enters, it gains vigilance and haste until end of turn. Put a +1/+1 counter on that Hero and a +1/+1 counter on Captain America.",
        ),
        (
            "Battering Ram",
            "Creature",
            "Whenever this creature becomes blocked by a Wall, destroy that Wall at end of combat.",
        ),
        (
            "Greatbow Doyen",
            "Creature",
            "Whenever an Archer you control deals damage to a creature, that Archer deals that much damage to that creature's controller.",
        ),
    ] {
        assert_prints_as_written(name, types, text);
    }
}

/// One program written once may stand in both branches of a choice.
#[test]
fn a_program_in_both_branches_prints_once() {
    assert_prints_as_written(
        "Yennett, Cryptic Sovereign",
        "Creature",
        "Whenever Yennett attacks, reveal the top card of your library. You may cast it without paying its mana cost if its mana value is odd. If you don't cast it, draw a card.",
    );
}

/// A target named in a repeated operand still lets a later use read as a pronoun.
#[test]
fn a_target_named_twice_is_a_pronoun_afterwards() {
    for (name, types, text) in [
        (
            "Gift of the Viper",
            "Instant",
            "Put a +1/+1 counter, a reach counter, and a deathtouch counter on target creature. Untap it.",
        ),
        (
            "Natural Selection",
            "Instant",
            "Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle.",
        ),
        (
            "Diplomacy of the Wastes",
            "Sorcery",
            "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card. If you control a Warrior, that player loses 2 life.",
        ),
    ] {
        let readings = engine().parse(name, text).unwrap().readings;
        assert_eq!(readings.len(), 1);
        for reading in readings {
            let types = [types.to_string()];
            assert_eq!(keyed(name, &reading, &types, text).as_deref(), Some(text));
        }
    }
}

/// A card that died names itself in its new zone as this card.
#[test]
fn a_card_that_died_names_itself_as_this_card() {
    assert_prints_as_written(
        "Endless Whispers",
        "Enchantment",
        "Each creature has \"When this creature dies, choose target opponent. That player puts this card from its owner's graveyard onto the battlefield under their control at the beginning of the next end step.\"",
    );
}

/// One sentence written for two triggers prints once, though each trigger
/// binds the card it names in its own way.
#[test]
fn one_sentence_for_two_triggers_prints_once() {
    for (name, types, text) in [
        (
            "Kaya's Ghostform",
            "Enchantment Aura",
            "Enchant creature or planeswalker you control\nWhen enchanted permanent dies or is put into exile, return that card to the battlefield under your control.",
        ),
        (
            "Jund Sojourners",
            "Creature",
            "When you cycle this card and when this creature dies, you may have it deal 1 damage to any target.\nCycling {2}{R}",
        ),
    ] {
        assert_prints_as_written(name, types, text);
    }
}

/// Statics a Class level writes apart print apart.
#[test]
fn a_class_level_prints_its_statics_apart() {
    let body = "When this Class enters, create a 2/2 green Wolf creature token.\n{1}{G}: Level 2\nWhenever you attack, put a +1/+1 counter on target attacking creature.\n{3}{G}: Level 3\nYou may look at the top card of your library any time.\nYou may cast creature spells from the top of your library.";
    for reminder in [
        "",
        "(Gain the next level as a sorcery to add its ability.)\n",
    ] {
        assert_prints_as_written(
            "Ranger Class",
            "Enchantment Class",
            &format!("{reminder}{body}"),
        );
    }
}

/// A reference's own lowered form, equal to the parse only canonically, still
/// finds the derivation of the written text. Sin's dying card also names
/// itself in its new zone as this card. A plain case prints as written with
/// no key: Fiendish Panda's "another" names the dead card in its graveyard,
/// which "other than this card" would not.
#[test]
fn a_reference_form_prints_along_its_canonical_derivation() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../tests/fixtures/reference-lowered-print.json"
    ))
    .unwrap();
    for case in &cases {
        let (name, text) = (
            case["name"].as_str().unwrap(),
            case["text"].as_str().unwrap(),
        );
        let types: Vec<String> = crate::model::value::from_value(&case["types"]).unwrap();
        let reference = &case["reference"];
        assert_ne!(*reference, only_reading(name, text));
        if case["plain"] == true {
            let plain = engine().print_keyed(name, reference, &types, &[]).unwrap();
            assert_eq!(plain.as_deref(), Some(text), "{name}");
        }
        if keyed(name, reference, &types, text).as_deref() == Some(text) {
            continue;
        }
        // A set key leaves a shortened name's spelling to the ordered trail.
        let trail = engine().trail_of(name, reference, text).unwrap().unwrap();
        let printed = engine().print_trail(name, reference, &trail).unwrap();
        assert_eq!(printed.as_deref(), Some(text), "{name}");
    }
}

/// A granted ability names its granting Aura and then tests that same Aura as "it".
#[test]
fn a_granted_ability_tests_its_granting_aura_as_it() {
    let name = "Heliod's Punishment";
    let text = "Enchant creature\nThis Aura enters with four task counters on it.\nEnchanted creature can't attack or block. It loses all abilities and has \"{T}: Remove a task counter from Heliod's Punishment. Then if it has no task counters on it, destroy Heliod's Punishment.\"";
    let face = node!({"characteristics": {"supertypes": [], "card_types": ["Enchantment"],
        "subtypes": ["Aura"], "mana_cost": [{"Generic": 1}, {"Color": "White"}],
        "color_indicator": [], "power_toughness": null, "loyalty": null, "defense": null}});
    let context = crate::model::value::from_value(&face["characteristics"]).unwrap();
    let parsed = engine().parse_card(name, text, &context).unwrap();
    assert_eq!(parsed.readings.len(), 1);
    let abilities = &parsed.readings[0].abilities;
    let granting = node!({"kind": "GrantingObject"}).to_string();
    assert_eq!(abilities.to_string().matches(&granting).count(), 3);
    let types = crate::corpus::print_context(&face);
    let key = engine()
        .derivation_of(name, abilities, text)
        .unwrap()
        .unwrap();
    let printed = engine().print_keyed(name, abilities, &types, &key).unwrap();
    assert_eq!(printed.as_deref(), Some(text));
}

#[test]
fn one_damage_event_prints_each_edited_amount_for_its_original_recipient() {
    let name = "Conduct Electricity";
    let text = "Conduct Electricity deals 6 damage to target creature and 2 damage to up to one target creature token.";
    let types = ["Instant".to_owned()];
    let mut reading = only_reading(name, text);
    assert_eq!(keyed(name, &reading, &types, text).as_deref(), Some(text));

    let instructions = reading[0]["args"]["body"]["instructions"]
        .as_array_mut()
        .unwrap();
    assert_eq!(instructions.len(), 1);
    let operation = &mut instructions[0]["args"]["operation"];
    assert_eq!(operation["kind"], "DealDamage");
    let args = &mut operation["args"];
    assert_eq!(args["amount"]["args"], 6);
    assert_eq!(args["additional"].as_array().unwrap().len(), 1);
    assert_eq!(args["additional"][0]["amount"]["args"], 2);
    args["amount"]["args"] = node!(5);
    args["additional"][0]["amount"]["args"] = node!(3);

    let output = engine()
        .print_keyed(name, &reading, &types, &[])
        .unwrap()
        .unwrap();
    assert_eq!(only_reading(name, &output), reading);
}

#[test]
fn schema_238_multipart_damage_keeps_both_target_origins() {
    let name = "Conduct Electricity";
    let text = "Conduct Electricity deals 6 damage to target creature and 2 damage to up to one target creature token.";
    let reading = only_reading(name, text);
    let mut legacy = node!({"schema_version":238,"layout":"Card","data":[],"faces":[{
        "schema_version":238,"name":name,"abilities":reading,
        "characteristics":{"supertypes":[],"card_types":["Instant"],"subtypes":[],
            "mana_cost":null,"color_indicator":[],"power_toughness":null,"loyalty":null,"defense":null}
    }]});
    const OPERATION: &str = "/faces/0/abilities/0/args/body/instructions/0/args/operation";
    let operation = legacy.pointer_mut(OPERATION).unwrap();
    let args = &operation["args"];
    let second = &args["additional"][0];
    *operation = node!({"kind":"DealDamageParts","args":{
        "source":args["source"],"preventable":args["preventable"],
        "parts":[
            {"recipients":args["recipients"],"amount":args["amount"]},
            {"recipients":second["recipients"],"amount":second["amount"]}
        ]
    }});
    let migrated = crate::model::migrate::mapped_read_json(&legacy.to_string()).unwrap();
    let card = crate::model::value::to_value(migrated.card).unwrap();
    assert_eq!(card["faces"][0]["abilities"], reading);
    assert_eq!(
        migrated.map.sites[&format!("{OPERATION}/args/parts/0/recipients/args/args/args/slot")],
        [format!("{OPERATION}/args/recipients/args/args/args/slot")]
    );
    assert_eq!(
        migrated.map.sites[&format!("{OPERATION}/args/parts/1/recipients/args/args")],
        [format!(
            "{OPERATION}/args/additional/0/recipients/args/args"
        )]
    );
}

#[test]
fn evenly_divided_damage_keeps_its_rider_when_the_amount_is_edited() {
    let name = "Dwarven Catapult";
    let text = "Dwarven Catapult deals X damage divided evenly, rounded down, among all creatures target opponent controls.";
    let types = ["Instant".to_owned()];
    let mut reading = only_reading(name, text);
    assert_eq!(keyed(name, &reading, &types, text).as_deref(), Some(text));

    let op = &mut reading[0]["args"]["body"]["instructions"][0]["args"]["operation"];
    assert_eq!(op["kind"], "DealDamage");
    assert_eq!(op["args"]["rider"], node!({"DividedEvenly":"Down"}));
    op["args"]["amount"] = node!({"kind":"Constant","args":6});
    let output = engine()
        .print_keyed(name, &reading, &types, &[])
        .unwrap()
        .unwrap();
    assert_eq!(only_reading(name, &output), reading);
}

#[test]
fn legacy_partial_redirect_keeps_its_cap_separate_from_the_shields_budget() {
    let text = "The next 1 damage that would be dealt to target creature this turn is dealt to another target creature instead.\nDraw a card.";
    let mut reading = only_reading("Carom", text);
    let shield = &mut reading[0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"];
    assert_eq!(
        shield["limit"],
        node!({"TotalDamage":{"kind":"Constant","args":1}})
    );
    let change = &mut shield["body"]["instructions"][0]["args"]["operation"]["args"]["change"];
    let recipients = change["RedirectDamage"]["recipients"].clone();
    assert_eq!(change["RedirectDamage"]["amount"], "All");
    *change = node!({"RedirectSomeDamage":[{"kind":"Constant","args":2},recipients]});
    let migrated = crate::model::migrate::abilities_from_238(&reading).unwrap();
    let shield = &migrated[0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"];
    assert_eq!(
        shield["limit"],
        node!({"TotalDamage":{"kind":"Constant","args":1}})
    );
    assert_eq!(
        shield["body"]["instructions"][0]["args"]["operation"]["args"]["change"],
        node!({"RedirectDamage":{"recipients":recipients,"amount":{"UpTo":{"kind":"Constant","args":2}}}})
    );
}

/// No text introduced a player here, so "that player" and "that spell's controller" cannot
/// be you. They would fill the search with prints that never read back.
#[test]
fn a_player_mentioned_before_is_never_you() {
    let name = "Oko, the Ringleader";
    let types = ["Legendary".to_string(), "Planeswalker".to_string()];
    let text = "+1: Draw two cards. If you've committed a crime this turn, discard a card. \
                Otherwise, discard two cards.";
    let written = "[+1]: Draw two cards. If you've committed a crime this turn, discard a card. \
                   Otherwise, discard two cards.";
    let parsed = engine().parse_types(name, text, &types).unwrap();
    assert_eq!(parsed.readings.len(), 1);
    let printed = engine()
        .render(name, &parsed.readings[0], &types, 1)
        .unwrap();
    assert_eq!(printed, [written]);
}
