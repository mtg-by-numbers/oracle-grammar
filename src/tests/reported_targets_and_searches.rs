//! Reported readings of a destroyed target, a turn without attacks, a search for every card
//! and the Nth spell of a turn (#89 to #92).
use super::reported_reader_corrections::{found, read};
use crate::model::value::{Value, node};

fn target() -> Value {
    node!({"kind": "Target", "args": {"slot": 0, "index": 0}})
}

#[test]
fn a_past_controller_is_asked_of_the_target() {
    // CR 702.12b: a permanent with indestructible isn't destroyed, but you still controlled it.
    for (name, text) in [
        (
            "Kellan, Inquisitive Prodigy",
            "Whenever Kellan attacks, destroy up to one target artifact. If you controlled that permanent, draw a card.",
        ),
        (
            "Gleeful Demolition",
            "When this creature enters, destroy target artifact. If you controlled that artifact, create three 1/1 red Phyrexian Goblin creature tokens.",
        ),
        (
            "Geistwave",
            "When this creature enters, return target nonland permanent to its owner's hand. If you controlled that permanent, draw a card.",
        ),
        (
            "Unyielding Gatekeeper",
            "When this creature is turned face up, exile another target nonland permanent. If you controlled it, return it to the battlefield tapped. Otherwise, its controller creates a 2/2 white and blue Detective creature token.",
        ),
        (
            "Synthetic Vandal",
            "When this creature enters, destroy target land. If you controlled that land, you gain 3 life.",
        ),
    ] {
        let abilities = read(name, "Creature — Human", "{2}{R}", text);
        let matches = found(&abilities, "ObjectMatches");
        assert_eq!(matches.len(), 1, "{name}: {abilities}");
        assert_eq!(matches[0]["object"], target(), "{name}: {abilities}");
        assert_eq!(matches[0]["filter"]["kind"], "ControlledBy", "{name}");
    }
}

#[test]
fn a_destroyed_target_keeps_its_counters_and_types() {
    let abilities = read(
        "Dismantle",
        "Sorcery",
        "{2}{R}",
        "Destroy target artifact. If that artifact had counters on it, put that many +1/+1 counters or charge counters on an artifact you control.",
    );
    assert_eq!(found(&abilities, "ObjectMatches")[0]["object"], target());
    let counted = found(&abilities, "CountCounters");
    assert_eq!(counted.len(), 2, "{abilities}");
    for count in counted {
        let one = node!({"kind": "Objects", "args": {"kind": "One", "args": target()}});
        assert_eq!(count["recipients"], one, "{abilities}");
    }
    let abilities = read(
        "Wild Magic Surge",
        "Instant",
        "{1}{R}",
        "Destroy target permanent an opponent controls. Its controller reveals cards from the top of their library until they reveal a permanent card that shares a card type with that permanent. They put that card onto the battlefield and the rest on the bottom of their library in a random order.",
    );
    assert_eq!(found(&abilities, "Shares")[0]["with"], target());
    let reveal = found(&abilities, "RevealUntil");
    assert_eq!(
        reveal[0]["library"],
        node!({"kind": "ControllerOf", "args": target()})
    );
}

#[test]
fn destroyed_this_way_still_names_the_result() {
    let abilities = read(
        "Shredder's Technique",
        "Sorcery",
        "{1}{B}",
        "Destroy target creature or enchantment. If an enchantment was destroyed this way, you lose 2 life.",
    );
    let result = found(&abilities, "Result");
    assert_eq!(result.len(), 1, "{abilities}");
    assert_eq!(result[0]["phase"], "Before");
}

#[test]
fn a_turn_without_attacks_is_read_from_its_events() {
    // "Its ability doesn't trigger at all if a creature attacked this turn", even one that has
    // left the battlefield.
    for (name, condition, attackers) in [
        (
            "Charging Cinderhorn",
            "no creatures attacked this turn",
            node!({"kind": "CardType", "args": "Creature"}),
        ),
        (
            "Synthetic Herald",
            "no Goblins attacked this turn",
            node!({"kind": "Subtype", "args": "Goblin"}),
        ),
    ] {
        let text = format!(
            "At the beginning of each player's end step, if {condition}, put a fury counter on this creature."
        );
        let abilities = read(name, "Creature — Elemental", "{3}{R}", &text);
        assert!(found(&abilities, "CountObjects").is_empty(), "{abilities}");
        let history = found(&abilities, "EventHistory");
        assert_eq!(history.len(), 1, "{abilities}");
        assert_eq!(history[0]["window"], "ThisTurn");
        assert_eq!(
            history[0]["event"],
            node!({"Object": {"event": "Attacks", "objects": attackers}})
        );
        assert_eq!(
            abilities[0]["args"]["intervening_if"]["args"]["test"]["args"],
            node!({"comparison": "Equal", "value": {"kind": "Constant", "args": 0}})
        );
    }
}

fn searched(name: &str, text: &str) -> Value {
    let abilities = read(name, "Sorcery", "{1}{B}", text);
    let search = found(&abilities, "Search");
    assert_eq!(search.len(), 1, "{name}: {abilities}");
    search[0]["choices"][0]["count"].clone()
}

#[test]
fn a_search_for_all_cards_differs_from_any_number() {
    // Extirpate: "you do have to exile the cards from the player's graveyard."
    // Memoricide: "you may leave any cards with that name in that target's graveyard".
    for (quantity, count) in [("all", "All"), ("any number of", "AnyNumber")] {
        for text in [
            "Choose target card in a graveyard other than a basic land card. Search its owner's graveyard, hand, and library for QUANTITY cards with the same name as that card and exile them. Then that player shuffles.",
            "Choose a nonland card name. Search target player's graveyard, hand, and library for QUANTITY cards with that name and exile them. Then that player shuffles.",
        ] {
            let text = text.replace("QUANTITY", quantity);
            assert_eq!(searched("Extirpate", &text), count, "{text}");
        }
    }
    assert_eq!(
        searched(
            "Haunting Echoes",
            "Exile all cards from target player's graveyard other than basic land cards. For each card exiled this way, search that player's library for all cards with the same name as that card and exile them. Then that player shuffles.",
        ),
        "All"
    );
}

#[test]
fn only_a_search_can_find_all() {
    let mut abilities = read(
        "Synthetic Wreck",
        "Sorcery",
        "{1}{R}",
        "Destroy any number of target artifacts.",
    );
    crate::engine::validate_abilities(&abilities).unwrap();
    abilities[0]["args"]["announcement"]["targets"][0]["count"] = node!("All");
    let why = crate::engine::validate_abilities(&abilities).unwrap_err();
    assert!(why.contains("only a search"), "{why}");
}

/// The one `NthEachTurn` event of a creature with this trigger.
fn counted(name: &str, event: &str) -> Value {
    let text = format!("Whenever {event}, draw a card.");
    let abilities = read(name, "Creature — Bird", "{1}{U}", &text);
    let counts = found(&abilities, "NthEachTurn");
    assert_eq!(counts.len(), 1, "{name}: {abilities}");
    counts[0].clone()
}

#[test]
fn the_nth_spell_of_a_turn_counts_all_players_together() {
    // Nullstone Gargoyle "cares about the first noncreature spell cast during a turn".
    for (event, nth) in [
        ("the fourth spell of a turn is cast", 4),
        ("the first noncreature spell of a turn is cast", 1),
        ("the third nonartifact spell of a turn is cast", 3),
    ] {
        let count = counted("Synthetic Watcher", event);
        assert_eq!(count["count"], "AllPlayers", "{event}");
        assert_eq!(count["event"]["Spell"]["players"]["kind"], "All");
        assert_eq!(count["test"]["args"]["value"]["args"], nth, "{event}");
    }
}

#[test]
fn a_players_nth_event_counts_each_player_alone() {
    for (event, players) in [
        ("a player casts their second spell each turn", "All"),
        (
            "a player casts their first multicolored spell each turn",
            "All",
        ),
        ("a player draws their second card each turn", "All"),
        (
            "an opponent casts their second spell each turn",
            "OpponentsOf",
        ),
        (
            "an opponent draws their second card each turn",
            "OpponentsOf",
        ),
        ("you cast your second spell each turn", "One"),
        ("you draw your second card each turn", "One"),
    ] {
        let count = counted("Synthetic Watcher", event);
        assert_eq!(count["count"], "PerPlayer", "{event}");
        let inner = if event.contains("draw") {
            "Player"
        } else {
            "Spell"
        };
        assert_eq!(count["event"][inner]["players"]["kind"], players, "{event}");
    }
}

#[test]
fn an_older_count_migrates_to_each_player() {
    // Schema 238 to 242 had one form, documented as "its player's count this turn".
    let mut abilities = read(
        "Synthetic Watcher",
        "Creature — Bird",
        "{1}{U}",
        "Whenever a player casts their second spell each turn, draw a card.",
    );
    let current = abilities.clone();
    abilities[0]["args"]
        .as_object_mut()
        .unwrap()
        .remove("resolution_exception")
        .unwrap();
    let event = &mut abilities[0]["args"]["event"]["NthEachTurn"];
    event.as_object_mut().unwrap().remove("count").unwrap();
    assert!(crate::engine::validate_abilities(&abilities).is_err());
    let migrated = crate::model::migrate::abilities_from_238(&abilities).unwrap();
    assert_eq!(migrated, current);
}

/// "Once" limits the process to two runs, whatever the condition says after the second.
#[test]
fn a_search_process_repeated_once_runs_at_most_twice() {
    let abilities = read(
        "Example",
        "Creature",
        "{2}{W}",
        "When this creature enters, you may search your library for a Plains card and put it onto the battlefield tapped. Then if an opponent controls more lands than you, repeat this process once. If you search your library this way, shuffle.",
    );
    let limited = found(&abilities, "RepeatableWithLimit");
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0]["amount"], node!({"kind":"Constant","args":2}));
    assert!(found(&abilities, "Repeatable").is_empty());
    let steps = limited[0]["body"]["instructions"].as_array().unwrap();
    assert_eq!(steps[0]["kind"], "Optional");
    assert_eq!(steps[1]["kind"], "If");
    let then = &steps[1]["args"]["then"]["instructions"][0];
    assert_eq!(then["args"]["operation"]["kind"], "RepeatProcess");
}
