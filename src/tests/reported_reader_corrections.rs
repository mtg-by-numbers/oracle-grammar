//! Reader-reported readings: token names, subtype edits, origins, zones,
//! spending, card filters, cost and damage antecedents, and defining types.
use crate::engine::CardReading;
use crate::export::{outcome, scryfall};
use crate::model::value::{Value, node};

/// The single exported reading of one Scryfall face, with its input context.
fn exported(
    name: &str,
    type_line: &str,
    mana_cost: &str,
    text: &str,
) -> (CardReading, crate::engine::CardInputContext) {
    let engine = crate::test_support::engine();
    let mut record = node!({
        "oracle_id": name, "layout": "normal", "name": name,
        "type_line": type_line, "mana_cost": mana_cost, "oracle_text": text
    });
    if type_line.contains("Creature") {
        record["power"] = node!("1");
        record["toughness"] = node!("1");
    }
    let faces = scryfall(&[record]).unwrap();
    let row = outcome(engine, &faces[0]);
    assert_eq!(row["status"], "unique", "{name}: {row}");
    let context: crate::engine::CardInputContext =
        crate::model::value::from_value_serde(&row["context"]).unwrap();
    let reading = CardReading {
        abilities: row["readings"][0]["card"]["abilities"].clone(),
        notes: Vec::new(),
    };
    (reading, context)
}

/// The single exported reading of one Scryfall face, after proving that its
/// keyed print reparses to the same reading.
fn read(name: &str, type_line: &str, mana_cost: &str, text: &str) -> Value {
    let engine = crate::test_support::engine();
    let (reading, context) = exported(name, type_line, mana_cost, text);
    let printed = engine
        .print_card_keyed_with_source(name, &reading, &context, &[])
        .unwrap()
        .unwrap_or_else(|| panic!("no print for {name}"));
    let parsed = engine
        .parse_card_with_source(name, &printed, &context)
        .unwrap();
    assert_eq!(
        parsed.readings.as_slice(),
        std::slice::from_ref(&reading),
        "{name}"
    );
    reading.abilities
}

/// Every node with this wire kind, or holding this externally tagged key.
fn all<'a>(value: &'a Value, tag: &str, out: &mut Vec<&'a Value>) {
    if value["kind"] == tag {
        out.push(&value["args"]);
    } else if let Some(inner) = value.get(tag).filter(|_| value.is_object()) {
        out.push(inner);
    }
    match value {
        Value::Array(items) => items.iter().for_each(|item| all(item, tag, out)),
        Value::Object(fields) => fields.values().for_each(|item| all(item, tag, out)),
        _ => {}
    }
}

fn found<'a>(value: &'a Value, tag: &str) -> Vec<&'a Value> {
    let mut out = Vec::new();
    all(value, tag, &mut out);
    out
}

fn permanent_types() -> Value {
    node!({"kind":"AnyOf","args":[
        {"kind":"CardType","args":"Artifact"},{"kind":"CardType","args":"Battle"},
        {"kind":"CardType","args":"Creature"},{"kind":"CardType","args":"Enchantment"},
        {"kind":"CardType","args":"Land"},{"kind":"CardType","args":"Planeswalker"}
    ]})
}

#[test]
fn heartwood_tokens_are_named_by_their_subtype() {
    let abilities = read(
        "Hungering Puppetbeast",
        "Artifact Creature — Beast Construct",
        "{3}{G}{G}",
        "When this creature enters, create a Heartwood token. (It's a red and green artifact with \"{T}: Add {R} or {G}.\")",
    );
    let [recipe] = found(&abilities, "Defined")[..] else {
        panic!("one defined token: {abilities}");
    };
    assert_eq!(recipe["name"], "FromSubtypes");
    assert_eq!(recipe["subtypes"], node!(["Heartwood"]));
}

#[test]
fn becoming_a_subtype_replaces_that_subtype_kind() {
    for (name, type_line, text, expected) in [
        (
            "Cyclopean Giant",
            "Creature — Zombie Giant",
            "When this creature dies, target land becomes a Swamp. Exile this card.",
            node!({"Replace":{"Land":["Swamp"]}}),
        ),
        (
            "Mild-Mannered Librarian",
            "Creature — Human",
            "{3}{G}: This creature becomes a Werewolf. Put two +1/+1 counters on it and you draw a card. Activate only once.",
            node!({"Replace":{"Creature":["Werewolf"]}}),
        ),
        (
            "Boldwyr Intimidator",
            "Creature — Giant Warrior",
            "{R}: Target creature becomes a Coward until end of turn.",
            node!({"Replace":{"Creature":["Coward"]}}),
        ),
    ] {
        let abilities = read(name, type_line, "{2}", text);
        assert_eq!(found(&abilities, "Subtypes"), [&expected], "{name}");
    }
}

#[test]
fn a_milled_card_is_played_from_the_graveyard() {
    let abilities = read(
        "Tablet of Discovery",
        "Artifact",
        "{2}{R}",
        "When this artifact enters, mill a card. You may play that card this turn.",
    );
    let [permission] = found(&abilities, "PlayPermission")[..] else {
        panic!("one play permission: {abilities}");
    };
    assert_eq!(permission["origins"], node!(["Graveyard"]));
}

#[test]
fn commanders_are_counted_in_every_zone() {
    let abilities = read(
        "Cactus Preserve",
        "Land — Desert",
        "",
        "{3}: Until end of turn, this land becomes an X/X green Plant creature with reach, where X is the greatest mana value among your commanders. It's still a land.",
    );
    let aggregates = found(&abilities, "Aggregate");
    assert!(!aggregates.is_empty(), "{abilities}");
    for aggregate in aggregates {
        assert_eq!(
            aggregate["objects"],
            node!({"kind":"AnyZone","args":{"kind":"AllOf","args":[
                {"kind":"State","args":"Commander"},
                {"kind":"OwnedBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
            ]}})
        );
    }
}

#[test]
fn spending_mana_of_any_type_is_distinct_from_any_color() {
    for (text, spend_as) in [
        (
            "You can spend mana of any type to cast creature spells.",
            "AnyType",
        ),
        (
            "You may spend mana as though it were mana of any color to cast creature spells.",
            "AnyColor",
        ),
    ] {
        let abilities = read("Spending Lens", "Artifact", "{3}", text);
        let [rule] = found(&abilities, "SpendManaAs")[..] else {
            panic!("one spending rule: {abilities}");
        };
        assert_eq!(rule["spend_as"], spend_as, "{text}");
    }
}

#[test]
fn permanent_cards_keep_their_type_test() {
    let moonshadow = read(
        "Moonshadow",
        "Creature — Elemental",
        "{B}",
        "Whenever one or more permanent cards are put into your graveyard from anywhere while this creature has a -1/-1 counter on it, remove a -1/-1 counter from this creature.",
    );
    let [moved] = found(&moonshadow, "ZoneChange")[..] else {
        panic!("one zone change: {moonshadow}");
    };
    assert_eq!(moved["objects"]["args"][0], permanent_types());
    let reward = read(
        "Faith's Reward",
        "Instant",
        "{3}{W}",
        "Return to the battlefield all permanent cards in your graveyard that were put there from the battlefield this turn.",
    );
    let [returned] = found(&reward, "Move")[..] else {
        panic!("one move: {reward}");
    };
    assert_eq!(
        returned["objects"]["args"]["filter"],
        node!({"kind":"AllOf","args":[
            permanent_types(),
            {"kind":"ArrivedThisTurn","args":{"from":"Battlefield"}}
        ]})
    );
}

#[test]
fn that_card_after_a_sacrifice_cost_names_the_new_graveyard_card() {
    let abilities = read(
        "The Guardian of Forever",
        "Legendary Artifact Creature — Construct",
        "{3}",
        "{4}, Sacrifice another nontoken creature: Return that card to the battlefield under its owner's control at the beginning of the next end step.",
    );
    let [returned] = found(&abilities, "Move")[..] else {
        panic!("one move: {abilities}");
    };
    assert_eq!(
        returned["objects"],
        node!({"kind":"One","args":{"kind":"Query","args":{"index":0,"objects":{
            "kind":"CostObjects","args":{
                "payment":"Activation","component":[1],"view":"Performed","phase":"After"
            }
        }}}})
    );
}

#[test]
fn damage_to_that_permanent_names_the_earlier_target() {
    let abilities = read(
        "Flourishing Grapple",
        "Instant",
        "{G}",
        "Target creature or planeswalker an opponent controls that's red or white loses all abilities until end of turn. Target creature you control deals damage equal to its power to that permanent.",
    );
    let [damage] = found(&abilities, "DealDamage")[..] else {
        panic!("one damage: {abilities}");
    };
    assert_eq!(
        damage["source"],
        node!({"kind":"Target","args":{"slot":1,"index":0}})
    );
    assert_eq!(
        damage["recipients"],
        node!({"kind":"Objects","args":{"kind":"One","args":{
            "kind":"Target","args":{"slot":0,"index":0}
        }}})
    );
}

#[test]
fn own_chosen_land_types_define_the_land() {
    let defining = node!({"CharacteristicDefining":{
        "keyword":null,"contributes_to_color_identity":true
    }});
    for (name, type_line, line, kind) in [
        (
            "Multiversal Passage",
            "Land",
            "This land is the chosen type.",
            &defining,
        ),
        (
            "Thran Portal",
            "Land — Gate",
            "This land is the chosen type in addition to its other types.",
            &defining,
        ),
        (
            "Convincing Mirage",
            "Enchantment — Aura",
            "Enchanted land is the chosen type.",
            &node!("Ordinary"),
        ),
    ] {
        let enchant = if name == "Convincing Mirage" {
            "Enchant land\nAs this Aura enters, choose a basic land type."
        } else {
            "As this land enters, choose a basic land type."
        };
        let abilities = read(name, type_line, "", &format!("{enchant}\n{line}"));
        let statics: Vec<_> = found(&abilities, "Static")
            .into_iter()
            .filter(|ability| found(ability, "ChosenType").len() == 1)
            .collect();
        let [chosen] = statics[..] else {
            panic!("one chosen-type static: {abilities}");
        };
        assert_eq!(&chosen["kind"], kind, "{name}");
    }
}

#[test]
fn cards_exiled_this_way_count_the_exiled_cards() {
    let expected = node!({
        "kind": "Matching",
        "args": {
            "objects": {"kind": "Transition", "args": {"result": 0, "phase": "After"}},
            "filter": {"kind": "InZone", "args": {"Shared": "Exile"}}
        }
    });
    for (name, type_line, mana_cost, text) in [
        (
            "Exile Ledger",
            "Sorcery",
            "{2}{G}",
            "Exile target player's graveyard. You gain 1 life for each card exiled this way.",
        ),
        (
            "Crypt Incursion",
            "Instant",
            "{2}{B}",
            "Exile all creature cards from target player's graveyard. You gain 3 life for each card exiled this way.",
        ),
        (
            "Honor the Fallen",
            "Instant",
            "{1}{W}",
            "Exile all creature cards from all graveyards. You gain 1 life for each card exiled this way.",
        ),
        (
            "Necromancer's Covenant",
            "Enchantment",
            "{3}{W}{B}{B}",
            "When this enchantment enters, exile all creature cards from target player's graveyard, then create a 2/2 black Zombie creature token for each card exiled this way.\nZombies you control have lifelink.",
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let [count] = found(&abilities, "CountObjects")[..] else {
            panic!("one count for {name}: {abilities}");
        };
        assert_eq!(count, &expected, "{name}");
        if name == "Crypt Incursion" {
            let [gain] = found(&abilities, "GainLife")[..] else {
                panic!("one life gain for {name}: {abilities}");
            };
            assert_eq!(
                gain["amount"],
                node!({"kind": "Multiply", "args": [
                    {"kind": "Constant", "args": 3},
                    {"kind": "CountObjects", "args": expected.clone()}
                ]})
            );
        }
        if name == "Necromancer's Covenant" {
            let [recipe] = found(&abilities, "Defined")[..] else {
                panic!("one token for {name}: {abilities}");
            };
            assert_eq!(recipe["colors"], node!(["Black"]));
            assert_eq!(recipe["subtypes"], node!(["Zombie"]));
            assert_eq!(
                recipe["power_toughness"],
                node!([{"kind": "Constant", "args": 2}, {"kind": "Constant", "args": 2}])
            );
        }
    }
    let filtered = read(
        "Grey Host Reinforcements",
        "Creature — Spirit",
        "{2}{W}",
        "Flying, ward {3}\nWhen this creature enters, exile target player's graveyard. Put a number of +1/+1 counters on this creature equal to the number of creature cards exiled this way.",
    );
    let [count] = found(&filtered, "CountObjects")[..] else {
        panic!("one filtered count: {filtered}");
    };
    assert_eq!(
        count,
        &node!({
            "kind": "Matching",
            "args": {
                "objects": {"kind": "Transition", "args": {"result": 0, "phase": "After"}},
                "filter": {"kind": "AllOf", "args": [
                    {"kind": "CardType", "args": "Creature"},
                    {"kind": "InZone", "args": {"Shared": "Exile"}}
                ]}
            }
        })
    );
}

#[test]
fn cards_exiled_this_way_must_follow_an_exile() {
    let name = "Revival Experiment";
    let returned = "For each permanent type, return up to one card of that type from your graveyard to the battlefield. You lose 3 life for each card returned this way. Exile Revival Experiment.";
    read(name, "Sorcery", "{4}{B}{G}", returned);
    let (_, context) = exported(name, "Sorcery", "{4}{B}{G}", returned);
    let exiled = returned.replace("returned this way", "exiled this way");
    let refused = crate::test_support::engine().parse_card_with_source(name, &exiled, &context);
    assert!(
        format!("{refused:?}").contains("need an earlier exile"),
        "{refused:?}"
    );
}

#[test]
fn once_during_each_of_your_turns_keeps_the_turn_window() {
    for (name, type_line, mana_cost, text) in [
        (
            "Vision, Spectral Synthezoid",
            "Legendary Artifact Creature — Synth Hero",
            "{3}{W}{U}",
            "Flying\nOnce during each of your turns, you may cast a noncreature or Robot spell from your hand without paying its mana cost.",
        ),
        (
            "Zaffai and the Tempests",
            "Legendary Creature — Human Wizard",
            "{4}{U}{R}",
            "Once during each of your turns, you may cast an instant or sorcery spell from your hand without paying its mana cost.",
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let [permission] = found(&abilities, "PlayPermission")[..] else {
            panic!("one play permission for {name}: {abilities}");
        };
        assert_eq!(
            permission["terms"]["limit"],
            node!({"EachTurn": 1}),
            "{name}"
        );
        assert_eq!(
            permission["terms"]["during"],
            node!({"kind": "One", "args": {"kind": "Affected"}}),
            "{name}"
        );
    }
    for text in [
        "Once during each of your turns, you may cast a spell from your hand by paying life equal to its mana value rather than paying its mana cost.",
        "Once during each of your turns, you may cast two spells from your hand by paying life equal to their mana values rather than paying their mana costs.",
    ] {
        let abilities = read("Access Maze", "Enchantment — Room", "{5}{B}{B}", text);
        let [action] = found(&abilities, "SpecialAction")[..] else {
            panic!("one special action for {text}: {abilities}");
        };
        assert_eq!(action["limit"], node!({"EachTurn": 1}), "{text}");
        assert_eq!(
            action["during"],
            node!({"kind": "One", "args": {"kind": "AbilityController"}}),
            "{text}"
        );
    }
}

#[test]
fn during_each_of_your_turns_cost_rules_keep_player_is_active() {
    let active = node!({"kind": "PlayerIsActive", "args": {"kind": "AbilityController"}});
    let advancing = read(
        "Advancing the Spirit",
        "Enchantment",
        "{2}{G}",
        "When this enchantment enters, draw a card.\nYou may pay {0} rather than pay the power-up cost of the first power-up ability you activate during each of your turns.",
    );
    let [conditional] = found(&advancing, "Conditional")[..] else {
        panic!("one conditional on Advancing the Spirit: {advancing}");
    };
    assert_eq!(conditional["condition"], active);
    let [keyword_cost] = found(conditional, "KeywordCost")[..] else {
        panic!("one keyword cost on Advancing the Spirit: {advancing}");
    };
    assert_eq!(keyword_cost["keyword"], "PowerUp");
    assert_eq!(keyword_cost["first_each_turn"], true);

    let head = read(
        "Head of the Class",
        "Creature — Kithkin Cleric",
        "{W}{B}",
        "The first spell you cast during each of your turns that targets a creature costs {W}{B} less to cast. This effect reduces only the amount of colored mana you pay.\nRepartee — Whenever you cast an instant or sorcery spell that targets a creature, this creature perpetually gets +1/+1.",
    );
    let [conditional] = found(&head, "Conditional")[..] else {
        panic!("one conditional on Head of the Class: {head}");
    };
    assert_eq!(conditional["condition"], active);
    assert_eq!(found(conditional, "SpellCost").len(), 1);

    let bruenor = read(
        "Bruenor Battlehammer",
        "Legendary Creature — Dwarf Warrior",
        "{2}{R}{W}",
        "You may pay {0} rather than pay the equip cost of the first equip ability you activate each turn.",
    );
    assert!(found(&bruenor, "Conditional").is_empty(), "{bruenor}");
    assert_eq!(found(&bruenor, "KeywordCost").len(), 1);
}

#[test]
fn filtered_and_trailing_exiled_this_way_counts_keep_exile_zone() {
    let exile = node!({"kind": "InZone", "args": {"Shared": "Exile"}});
    for (name, type_line, mana_cost, text, expected_counts) in [
        (
            "Malanthrope",
            "Creature — Tyranid",
            "{1}{B}{G}",
            "Flying\nScavenge the Dead — When this creature enters, exile target player's graveyard. Put a +1/+1 counter on this creature for each creature card exiled this way.",
            1,
        ),
        (
            "Tymaret, Chosen from Death",
            "Legendary Enchantment Creature — Demigod",
            "{B}{B}",
            "{1}{B}: Exile up to two target cards from graveyards. You gain 1 life for each creature card exiled this way.",
            1,
        ),
        (
            "Froghemoth",
            "Creature — Frog Horror",
            "{3}{G}{G}",
            "Whenever this creature deals combat damage to a player, exile up to that many target cards from their graveyard. Put a +1/+1 counter on this creature for each creature card exiled this way. You gain 1 life for each noncreature card exiled this way.",
            2,
        ),
        (
            "Pako, Arcane Retriever",
            "Legendary Creature — Elemental Dog",
            "{3}{R}{G}",
            "Whenever Pako attacks, exile the top card of each player's library and put a fetch counter on each of them. Put a +1/+1 counter on Pako for each noncreature card exiled this way.",
            1,
        ),
        (
            "Waste Management",
            "Instant",
            "{1}{B}",
            "Kicker {2}{B}\nExile up to two target cards from a single graveyard. If this spell was kicked, instead exile target player's graveyard. Create a 2/2 black Rogue creature token for each creature card exiled this way.",
            2,
        ),
        (
            "Trench Gorger",
            "Creature — Leviathan",
            "{6}{U}{U}",
            "When this creature enters, you may search your library for any number of land cards, exile them, then shuffle. If you do, this creature has base power and base toughness each equal to the number of cards exiled this way.",
            2,
        ),
        (
            "Rally the Horde",
            "Sorcery",
            "{5}{R}",
            "Exile the top card of your library. Exile the top card of your library. Exile the top card of your library. If the last card exiled isn't a land card, repeat this process. Create a 1/1 red Warrior creature token for each nonland card exiled this way.",
            1,
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let counts = found(&abilities, "CountObjects");
        assert_eq!(counts.len(), expected_counts, "{name}: {abilities}");
        for count in counts {
            assert_eq!(count["kind"], "Matching", "{name}: {count}");
            assert!(
                found(&count["args"]["filter"], "InZone").contains(&&exile["args"]),
                "{name}: missing Exile zone filter in {count}"
            );
        }
    }
}

#[test]
fn leading_and_departure_exiled_this_way_counts_keep_exile_zone() {
    let exile = node!({"Shared": "Exile"});
    for (name, type_line, mana_cost, text) in [
        (
            "Release to Memory",
            "Instant",
            "{2}{W}",
            "Exile target opponent's graveyard. For each creature card exiled this way, create a 1/1 colorless Spirit creature token.",
        ),
        (
            "Graveyard Glutton",
            "Creature — Zombie",
            "{3}{B}{B}",
            "Whenever this creature enters or attacks, exile up to two target cards from graveyards. For each creature card exiled this way, each opponent loses 1 life and you gain 1 life.",
        ),
        (
            "Culmination of Studies",
            "Sorcery",
            "{X}{U}{R}",
            "Exile the top X cards of your library. For each land card exiled this way, create a Treasure token. For each blue card exiled this way, draw a card. For each red card exiled this way, Culmination of Studies deals 1 damage to each opponent.",
        ),
        (
            "Midnight Ritual",
            "Sorcery",
            "{X}{2}{B}",
            "Exile X target creature cards from your graveyard. For each creature card exiled this way, create a 2/2 black Zombie creature token.",
        ),
        (
            "Suffer the Past",
            "Instant",
            "{X}{B}",
            "Exile X target cards from target player's graveyard. For each card exiled this way, that player loses 1 life and you gain 1 life.",
        ),
        (
            "Specter of Mortality",
            "Creature — Specter",
            "{3}{B}{B}",
            "Flying\nWhen this creature enters, you may exile one or more creature cards from your graveyard. When you do, each other creature gets -X/-X until end of turn, where X is the number of cards exiled this way.",
        ),
        (
            "Siren's Ruse",
            "Instant",
            "{1}{U}",
            "Exile target creature you control, then return that card to the battlefield under its owner's control. If a Pirate was exiled this way, draw a card.",
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let counts = found(&abilities, "CountObjects");
        assert!(!counts.is_empty(), "{name}: {abilities}");
        for count in counts {
            assert!(
                found(count, "InZone").contains(&&exile),
                "{name}: missing Exile zone filter in {count}"
            );
        }
    }
    for (name, type_line, mana_cost, text) in [
        (
            "Hour of Need",
            "Instant",
            "{2}{U}",
            "Exile any number of target creatures. For each creature exiled this way, its controller creates a 4/4 blue Sphinx creature token with flying.",
        ),
        (
            "Martyr's Cry",
            "Sorcery",
            "{W}{W}",
            "Exile all white creatures. For each creature exiled this way, its controller draws a card.",
        ),
        (
            "Sunfall",
            "Sorcery",
            "{3}{W}{W}",
            "Exile all creatures. Incubate X, where X is the number of creatures exiled this way. (Create an Incubator token with X +1/+1 counters on it and \"{2}: Transform this token.\" It transforms into a 0/0 Phyrexian artifact creature.)",
        ),
        (
            "Abdel Adrian, Gorion's Ward",
            "Legendary Creature — Human Warrior",
            "{4}{W}",
            "When Abdel Adrian enters, exile any number of other nonland permanents you control until Abdel Adrian leaves the battlefield. Create a 1/1 white Soldier creature token for each permanent exiled this way.",
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let transitions = found(&abilities, "TransitionWhere");
        assert!(!transitions.is_empty(), "{name}: {abilities}");
        for transition in transitions {
            assert_eq!(transition["from"], "Battlefield", "{name}: {transition}");
            assert_eq!(transition["to"], "Exile", "{name}: {transition}");
        }
    }
    let dragonhawk = read(
        "Dragonhawk, Fate's Tempest",
        "Legendary Creature — Bird Dragon",
        "{3}{R}{R}",
        "Flying\nWhenever Dragonhawk enters or attacks, exile the top X cards of your library, where X is the number of creatures you control with power 4 or greater. You may play those cards until your next end step. At the beginning of your next end step, Dragonhawk deals 2 damage to each opponent for each of those cards that are still exiled.",
    );
    let delayed_counts: Vec<_> = found(&dragonhawk, "CountObjects")
        .into_iter()
        .filter(|count| count["kind"] == "InZone")
        .collect();
    assert_eq!(delayed_counts.len(), 1, "{dragonhawk}");
    assert_eq!(delayed_counts[0]["args"]["zone"], "Exile");
}

#[test]
fn graveyard_this_way_receipts_filter_graveyard_arrivals() {
    for (name, type_line, mana_cost, text) in [
        (
            "Coerced Confession",
            "Sorcery",
            "{4}{U/B}",
            "Target player mills four cards. You draw a card for each creature card put into their graveyard this way.",
        ),
        (
            "Patient Rebuilding",
            "Enchantment",
            "{3}{U}{U}",
            "At the beginning of your upkeep, target opponent mills three cards, then you draw a card for each land card put into their graveyard this way.",
        ),
        (
            "Liliana's Indignation",
            "Sorcery",
            "{X}{B}",
            "Mill X cards. Target player loses 2 life for each creature card put into your graveyard this way.",
        ),
        (
            "Come Back Wrong",
            "Sorcery",
            "{2}{B}",
            "Destroy target creature. If a creature card is put into a graveyard this way, return it to the battlefield under your control. Sacrifice it at the beginning of your next end step.",
        ),
        (
            "Dread Summons",
            "Sorcery",
            "{X}{B}{B}",
            "Each player mills X cards. For each creature card put into a graveyard this way, you create a tapped 2/2 black Zombie creature token.",
        ),
        (
            "Stitcher Geralf",
            "Legendary Creature — Human Wizard",
            "{3}{U}{U}",
            "{2}{U}, {T}: Each player mills three cards. Exile up to two creature cards put into graveyards this way. Create an X/X blue Zombie creature token, where X is the total power of the cards exiled this way.",
        ),
        (
            "Song of Blood",
            "Sorcery",
            "{1}{R}",
            "Mill four cards. Whenever a creature attacks this turn, it gets +1/+0 until end of turn for each creature card put into your graveyard this way.",
        ),
        (
            "Helm of Obedience",
            "Artifact",
            "{4}",
            "{X}, {T}: Target opponent mills a card, then repeats this process until a creature card or X cards have been put into their graveyard this way, whichever comes first. If one or more creature cards were put into that graveyard this way, sacrifice this artifact and put one of them onto the battlefield under your control. X can't be 0.",
        ),
        (
            "Discerning Taste",
            "Sorcery",
            "{2}{B}",
            "Look at the top four cards of your library. Put one of them into your hand and the rest into your graveyard. You gain life equal to the greatest power among creature cards put into your graveyard this way.",
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let transitions = found(&abilities, "TransitionWhere");
        assert!(!transitions.is_empty(), "{name}: {abilities}");
        assert!(
            transitions
                .iter()
                .all(|t| t["phase"] == "After" && t["to"] == "Graveyard"),
            "{name}: {transitions:?}"
        );
    }
    for (name, type_line, mana_cost, text) in [
        (
            "Terastodon",
            "Creature — Elephant",
            "{6}{G}{G}",
            "When this creature enters, you may destroy up to three target noncreature permanents. For each permanent put into a graveyard this way, its controller creates a 3/3 green Elephant creature token.",
        ),
        (
            "Builder's Bane",
            "Sorcery",
            "{X}{X}{R}",
            "Destroy X target artifacts. Builder's Bane deals damage to each player equal to the number of artifacts they controlled that were put into a graveyard this way.",
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let transitions = found(&abilities, "TransitionWhere");
        assert_eq!(transitions.len(), 1, "{name}: {abilities}");
        assert_eq!(transitions[0]["phase"], "Before", "{name}");
        assert_eq!(transitions[0]["from"], "Battlefield", "{name}");
        assert_eq!(transitions[0]["to"], "Graveyard", "{name}");
    }
    let mill_control = read(
        "Mill control",
        "Sorcery",
        "{1}{B}",
        "Mill four cards. You gain 1 life for each creature card milled this way.",
    );
    assert!(found(&mill_control, "TransitionWhere").is_empty());
    assert_eq!(found(&mill_control, "Transition").len(), 1);
}

#[test]
fn negative_and_outside_hand_casts_restrict_to_caster_hand() {
    let controller = node!({"kind": "One", "args": {"kind": "AbilityController"}});
    let caster =
        node!({"kind": "One", "args": {"kind": "CasterOf", "args": {"kind": "Candidate"}}});
    for (name, type_line, mana_cost, text) in [
        (
            "Phage the Untouchable",
            "Legendary Creature — Avatar Minion",
            "{3}{B}{B}{B}{B}",
            "When Phage enters, if you didn't cast it from your hand, you lose the game.",
        ),
        (
            "Epochrasite",
            "Artifact Creature — Construct",
            "{2}",
            "This creature enters with three +1/+1 counters on it if you didn't cast it from your hand.",
        ),
        (
            "Chainer, Nightmare Adept",
            "Legendary Creature — Human Minion",
            "{2}{B}{R}",
            "Whenever a nontoken creature you control enters, if you didn't cast it from your hand, it gains haste until your next turn.",
        ),
        (
            "Iname as One",
            "Legendary Creature — Spirit",
            "{8}{B}{B}{G}{G}",
            "When Iname as One enters, if you cast it from your hand, you may search your library for a Spirit permanent card, put it onto the battlefield, then shuffle.",
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let casts: Vec<_> = found(&abilities, "Cast")
            .into_iter()
            .filter(|cast| cast.is_object() && !cast["from"].is_null())
            .collect();
        assert_eq!(casts.len(), 1, "{name}: {abilities}");
        assert_eq!(casts[0]["by"], controller, "{name}: {}", casts[0]);
        assert_eq!(
            casts[0]["from"]["Players"]["players"], controller,
            "{name}: {}",
            casts[0]
        );
    }
    for (name, type_line, mana_cost, text) in [
        (
            "Shadow of the Goblin",
            "Enchantment",
            "{1}{R}",
            "Whenever you play a land or cast a spell from anywhere other than your hand, this enchantment deals 1 damage to each opponent.",
        ),
        (
            "Spider-Man 2099",
            "Legendary Creature — Spider Human Hero",
            "{U}{R}",
            "At the beginning of your end step, if you've played a land or cast a spell this turn from anywhere other than your hand, Spider-Man 2099 deals damage equal to his power to any target.",
        ),
        (
            "Origin control",
            "Enchantment",
            "{2}{U}",
            "Whenever you cast a spell from anywhere other than your hand, draw a card.",
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let casts: Vec<_> = found(&abilities, "Cast")
            .into_iter()
            .filter(|cast| cast.is_object() && !cast["from"].is_null())
            .collect();
        assert_eq!(casts.len(), 1, "{name}: {abilities}");
        assert!(casts[0]["by"].is_null(), "{name}: {}", casts[0]);
        assert_eq!(
            casts[0]["from"]["Players"]["players"], caster,
            "{name}: {}",
            casts[0]
        );
    }
}

#[test]
fn two_chosen_graveyard_returns_share_one_joint_move() {
    for (name, text, count_key, optionals) in [
        (
            "Sudden Reclamation",
            "Mill four cards, then return a creature card and a land card from your graveyard to your hand.",
            "AsManyAsCan",
            0,
        ),
        (
            "Druidic Ritual",
            "You may mill three cards. Then return up to one creature card and up to one land card from your graveyard to your hand.",
            "UpTo",
            1,
        ),
    ] {
        let abilities = read(name, "Sorcery", "{2}{G}", text);
        let choices = found(&abilities, "ChooseObjects");
        assert_eq!(choices.len(), 2, "{name}: {abilities}");
        assert_eq!(choices[0]["count"][count_key]["args"], 1, "{name}");
        assert_eq!(choices[1]["count"][count_key]["args"], 1, "{name}");
        assert_eq!(
            found(&choices[1]["objects"]["args"]["filter"], "Selected"),
            vec![&node!(0)],
            "{name}: second choice must exclude first selection"
        );
        let moves = found(&abilities, "Move");
        assert_eq!(moves.len(), 1, "{name}: {abilities}");
        assert_eq!(
            moves[0]["objects"],
            node!({"kind": "Union", "args": [{"kind": "Selected", "args": 0}, {"kind": "Selected", "args": 1}]}),
            "{name}"
        );
        assert_eq!(found(&abilities, "Optional").len(), optionals, "{name}");
    }
    let retrieve = read(
        "Retrieve",
        "Sorcery",
        "{2}{G}",
        "Return up to one target creature card and up to one target noncreature permanent card from your graveyard to your hand. Exile Retrieve.",
    );
    assert_eq!(found(&retrieve, "Move").len(), 2);
    let collapse = read(
        "Structural Collapse",
        "Sorcery",
        "{5}{R}",
        "Target player sacrifices an artifact and a land of their choice. Structural Collapse deals 2 damage to that player.",
    );
    assert_eq!(found(&collapse, "Together").len(), 1);
}

#[test]
fn up_to_hand_and_sacrifice_keep_use_up_to_counts() {
    let up_to_two = node!({"UpTo": {"kind": "Constant", "args": 2}});
    let as_many_two = node!({"AsManyAsCan": {"kind": "Constant", "args": 2}});
    let up_to_one = node!({"UpTo": {"kind": "Constant", "args": 1}});
    for (name, type_line, mana_cost, text, expected) in [
        (
            "The Mana Rig",
            "Legendary Artifact",
            "{3}",
            "{X}{X}{X}, {T}: Look at the top X cards of your library. Put up to two of them into your hand and the rest on the bottom of your library in a random order.",
            &up_to_two,
        ),
        (
            "Thassa's Intervention",
            "Instant",
            "{X}{U}{U}",
            "Choose one —\n• Look at the top X cards of your library. Put up to two of them into your hand and the rest on the bottom of your library in a random order.\n• Counter target spell unless its controller pays twice {X}.",
            &up_to_two,
        ),
        (
            "Thassa's Intervention mode",
            "Instant",
            "{X}{U}{U}",
            "Look at the top X cards of your library. Put up to two of them into your hand and the rest on the bottom of your library in a random order.",
            &up_to_two,
        ),
        (
            "Thassa's Oracle",
            "Creature — Merfolk Wizard",
            "{U}{U}",
            "When this creature enters, look at the top X cards of your library, where X is your devotion to blue. Put up to one of them on top of your library and the rest on the bottom of your library in a random order.",
            &up_to_one,
        ),
        (
            "Dig Through Time",
            "Instant",
            "{6}{U}{U}",
            "Look at the top seven cards of your library. Put two of them into your hand and the rest on the bottom of your library in any order.",
            &as_many_two,
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let choices = found(&abilities, "ChooseObjects");
        assert_eq!(choices.len(), 1, "{name}: {abilities}");
        assert_eq!(&choices[0]["count"], expected, "{name}: {}", choices[0]);
    }
    for (name, type_line, mana_cost, text) in [
        (
            "Archfiend of Depravity",
            "Creature — Demon",
            "{3}{B}{B}",
            "Flying\nAt the beginning of each opponent's end step, that player chooses up to two creatures they control, then sacrifices the rest.",
        ),
        (
            "Covetous Elegy",
            "Sorcery",
            "{4}{W}{B}",
            "Each player chooses up to two creatures they control, then sacrifices the rest. Then you create a tapped Treasure token for each creature your opponents control.",
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        assert!(found(&abilities, "SacrificeAllBut").is_empty(), "{name}");
        let choices = found(&abilities, "ChooseObjects");
        assert_eq!(choices.len(), 1, "{name}: {abilities}");
        assert_eq!(choices[0]["count"], up_to_two, "{name}");
        assert_eq!(found(&abilities, "Unselected"), vec![&node!(0)], "{name}");
    }
    let firebombers = read(
        "Keldon Firebombers",
        "Creature — Human Soldier",
        "{3}{R}{R}",
        "When this creature enters, each player sacrifices all lands they control except for three.",
    );
    assert_eq!(found(&firebombers, "SacrificeAllBut").len(), 1);
    let razia = read(
        "Razia's Purification",
        "Sorcery",
        "{4}{R}{W}",
        "Each player chooses three permanents they control, then sacrifices the rest.",
    );
    assert_eq!(
        found(&razia, "ChooseObjects")[0]["count"],
        node!({"AsManyAsCan": {"kind": "Constant", "args": 3}})
    );
}

#[test]
fn mana_and_life_payments_keep_one_combined_cost() {
    for (name, type_line, mana_cost, text, expected_parts) in [
        (
            "Purgatory",
            "Enchantment",
            "{2}{W}{B}",
            "At the beginning of your upkeep, you may pay {4} and 2 life. If you do, return a card exiled with this enchantment to the battlefield.",
            vec!["Mana", "Life"],
        ),
        (
            "Zoraline, Cosmos Caller",
            "Legendary Creature — Bat Cleric",
            "{1}{W}{B}",
            "Whenever Zoraline enters or attacks, you may pay {W}{B} and 2 life. When you do, return target nonland permanent card with mana value 3 or less from your graveyard to the battlefield with a finality counter on it.",
            vec!["Mana", "Life"],
        ),
        (
            "Miara, Thorn of the Glade",
            "Legendary Creature — Elf Scout",
            "{1}{B}",
            "Whenever Miara or another Elf you control dies, you may pay {1} and 1 life. If you do, draw a card.",
            vec!["Mana", "Life"],
        ),
        (
            "Emberwilde Djinn",
            "Creature — Djinn",
            "{2}{R}{R}",
            "At the beginning of each player's upkeep, that player may pay {R}{R} or 2 life. If the player does, they gain control of this creature.",
            vec!["Choice"],
        ),
    ] {
        let abilities = read(name, type_line, mana_cost, text);
        let payments = found(&abilities, "PayCost");
        assert_eq!(payments.len(), 1, "{name}: {abilities}");
        let parts: Vec<_> = payments[0]["cost"]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| part.as_object().unwrap().keys().next().unwrap().as_str())
            .collect();
        assert_eq!(parts, expected_parts, "{name}: {}", payments[0]);
    }
}
