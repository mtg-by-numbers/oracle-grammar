//! Whose side an evasion word reads, the source of a countered ability, the
//! turn a history names, choices that must be made and types that are set.
use super::reported_reader_corrections::{found, read};
use super::{node, validate_abilities};
use crate::model::value::Value;

/// The permanents whose ability is in the receipt of the counter.
fn from_a_permanent() -> Value {
    node!({"kind":"AbilityOf","args":{"kind":"InZone","args":{"Shared":"Battlefield"}}})
}

#[test]
fn a_blocker_read_as_having_shadow_is_not_an_attacker_read_as_lacking_it() {
    let rule = |words: &str| {
        read(
            "Shade Warden",
            "Creature — Spirit",
            "{W}",
            &format!("This creature can block creatures with shadow {words}."),
        )
    };
    let holder = rule("as though it had shadow");
    let attackers = rule("as though they didn't have shadow");
    assert_eq!(found(&holder, "BlocksAsThoughHas")[0]["evasion"], "Shadow");
    assert!(found(&holder, "BlocksDespite").is_empty());
    assert_eq!(found(&attackers, "BlocksDespite")[0]["evasion"], "Shadow");
    assert!(found(&attackers, "BlocksAsThoughHas").is_empty());
}

#[test]
fn that_permanent_is_the_source_of_the_countered_ability() {
    let destroy = read(
        "Land Ward",
        "Instant",
        "{2}{U}",
        "Counter target spell or ability an opponent controls that targets a land you control. If a permanent's ability is countered this way, destroy that permanent.\nDraw two cards.",
    );
    let quiet = read(
        "Quiet the Relic",
        "Instant",
        "{1}{U}",
        "Counter target activated or triggered ability. If a permanent's ability is countered this way, activated abilities of that permanent can't be activated this turn.",
    );
    let strip = read(
        "Tidal Warden",
        "Creature — Merfolk",
        "{1}{U}",
        "When this creature enters, counter up to one target activated or triggered ability. If an ability of an artifact, creature, or planeswalker is countered this way, that permanent loses all abilities for as long as this creature remains on the battlefield.",
    );
    for card in [&destroy, &quiet, &strip] {
        assert_eq!(found(card, "If").len(), 1);
        assert_eq!(found(card, "SourceOf").len(), 1);
    }
    for card in [&destroy, &quiet] {
        let tested = found(card, "Matching");
        assert!(tested.iter().any(|set| set["filter"] == from_a_permanent()));
    }
    // The kinds are the permanent's; an ability on the stack has none.
    let source = found(&strip, "AbilityOf")[0];
    assert_eq!(found(source, "InZone").len(), 1);
    assert_eq!(found(source, "CardType").len(), 3);
    // A countered spell destroys nothing, and either way two cards are drawn.
    let options = &destroy[0]["args"]["announcement"]["modes"]["options"];
    assert!(found(&options[0], "Destroy").is_empty());
    assert_eq!(found(&options[1], "Destroy").len(), 1);
    for option in [&options[0], &options[1]] {
        assert_eq!(found(option, "Draw").len(), 1);
        assert!(
            found(option, "If")
                .iter()
                .all(|test| found(test, "Draw").is_empty())
        );
    }
}

#[test]
fn last_turn_and_their_last_turn_are_two_windows() {
    let entered = read(
        "Tidekeeper",
        "Enchantment Creature — God",
        "{2}{W}{U}",
        "At the beginning of each upkeep, if you had another creature enter the battlefield under your control last turn, draw a card.",
    );
    assert_eq!(found(&entered, "EventHistory")[0]["window"], "LastTurn");
    let attacked = read(
        "Elder Avenger",
        "Creature — Dragon",
        "{4}{G}",
        "Whenever this creature deals combat damage to a player, if that player attacked you during their last turn, exile target nonland permanent that player controls.",
    );
    let history = found(&attacked, "EventHistory")[0];
    let by = &found(history, "Attack")[0]["by"];
    assert_eq!(history["window"]["LastTurnOf"], by["args"]);
}

#[test]
fn a_card_of_each_value_must_be_chosen() {
    let card = read(
        "Raise the Ranks",
        "Sorcery",
        "{3}{B}",
        "Choose a creature card with mana value 1 in your graveyard, then do the same for creature cards with mana value 2 and 3. Return those cards to the battlefield.",
    );
    let step = &found(&card, "WithSelections")[0]["steps"][0];
    assert!(step["count"].get("AsManyAsCan").is_some());
}

#[test]
fn a_revealed_card_that_could_not_be_cast_was_not_cast() {
    let card = read(
        "Kindred Call",
        "Enchantment",
        "{2}{G}",
        "At the beginning of your upkeep, reveal the top card of your library. If it's a creature card that shares a creature type with a creature you control, you may cast it without paying its mana cost. If you don't cast it, put it on the bottom of your library.",
    );
    let body = &card[0]["args"]["body"]["instructions"];
    let test = &body[1]["args"];
    let kept = |branch: &Value| found(branch, "Move").len();
    assert_eq!(kept(&test["then"]), 1);
    assert_eq!(kept(&test["otherwise"]), 1);
    assert!(found(&test["otherwise"], "PayCost").is_empty());
}

#[test]
fn becoming_an_artifact_by_name_sets_the_types() {
    let card = read(
        "The Cold Forge",
        "Legendary Artifact",
        "{2}",
        "Whenever a legendary creature you control enters, you may have The Cold Forge become a legendary Equipment artifact named The Cold Forge. If you do, it gains equip {3} and \"Equipped creature gets +3/+3\" and loses all other abilities.",
    );
    assert_eq!(found(&card, "SetCardTypes")[0], &node!(["Artifact"]));
    assert_eq!(
        found(&card, "Subtypes")[0],
        &node!({"Replace":{"Artifact":["Equipment"]}})
    );
    assert!(found(&card, "AddCardType").is_empty());
}

#[test]
fn one_verb_puts_the_counters_of_both_kinds_at_once() {
    let card = read(
        "Hall of Names",
        "Land",
        "",
        "{T}: Choose target commander that entered this turn. Put a +1/+1 counter on it if it's a creature and a loyalty counter on it if it's a planeswalker.",
    );
    let puts = found(&card, "PutCounters");
    assert_eq!(puts.len(), 1);
    let placements = puts[0]["placements"].as_array().unwrap();
    assert_eq!(placements.len(), 2);
    for (placement, kind) in placements.iter().zip(["Creature", "Planeswalker"]) {
        let narrowed = found(&placement["recipients"], "Matching")[0];
        assert_eq!(narrowed["filter"], node!({"kind":"CardType","args":kind}));
    }
    assert!(found(&card, "If").is_empty());
}

#[test]
fn targets_from_your_graveyard_are_in_yours() {
    let card = read(
        "Kesh, Chaos Reader",
        "Legendary Planeswalker — Kaya",
        "{3}{R}",
        "−6: Exile any number of target cards from your graveyard. Add {R} for each card exiled this way. You may play those cards this turn.",
    );
    let target = &card[0]["args"]["announcement"]["targets"][0]["filter"];
    assert_eq!(found(target, "Players")[0]["zone"], "Graveyard");
}

#[test]
fn only_an_instant_or_sorcery_cast_this_way_is_exiled() {
    let card = read(
        "Vault Wyrm",
        "Creature — Dragon",
        "{3}{R}",
        "When this creature enters, you may cast target instant, sorcery, or artifact card from your graveyard without paying its mana cost. If an instant or sorcery spell cast this way would be put into your graveyard, exile it instead.",
    );
    let terms = &found(&card, "PlayCards")[0]["terms"];
    assert_ne!(terms["into_exile"], true);
    let moved = found(&card, "CreateReplacement")[0];
    assert_eq!(found(&moved["event"], "CardType").len(), 2);
    validate_abilities(&card).unwrap();
}

#[test]
fn a_draw_at_the_next_turns_upkeep_waits_for_the_next_turn() {
    let card = read(
        "Verdant Riddle",
        "Instant",
        "{W}",
        "Cast this spell only during the declare blockers step.\nTarget unblocked attacking creature becomes blocked. (This spell works on creatures that can't be blocked.)\nDraw a card at the beginning of the next turn's upkeep.",
    );
    let delayed = found(&card, "CreateDelayedTrigger");
    assert_eq!(delayed.len(), 1);
    assert_eq!(delayed[0]["start"], "NextTurn");
}
