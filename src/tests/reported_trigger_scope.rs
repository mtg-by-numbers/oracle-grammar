//! Defender identity, delayed choices and trigger resolution in reports #156–159.
use super::reported_reader_corrections::{found, read};
use super::{node, printed_types, validate_abilities};
use crate::model::{canonical, migrate};

#[test]
fn one_attacker_per_player_keeps_the_individual_attacker_as_subject() {
    let yuriko = read(
        "Yuriko, Blade of the Mighty",
        "Legendary Creature — Human Samurai",
        "{3}{W}",
        "Whenever a creature you control attacks a player alone, it gains double strike until end of turn.",
    );
    let rafiq = read(
        "Rafiq of the Many",
        "Legendary Creature — Human Knight",
        "{1}{G}{W}{U}",
        "Whenever a creature you control attacks alone, it gains double strike until end of turn.",
    );
    let attack = &yuriko[0]["args"]["event"]["Attack"];
    let alone = &rafiq[0]["args"]["event"]["Object"];
    assert_eq!(alone["event"], "AttacksAlone");
    assert_eq!(attack["attackers"], alone["objects"]);
    assert_eq!(
        attack["defenders"],
        node!({"PlayersAttackedAlone":{"kind":"All"}})
    );
    assert_eq!(found(&yuriko, "EventSubject").len(), 1);
    assert_eq!(yuriko[0]["args"]["body"], rafiq[0]["args"]["body"]);
}

#[test]
fn the_end_step_trigger_offers_the_return_of_the_same_graveyard_card() {
    let tiana = read(
        "Tiana, Ship's Caretaker",
        "Legendary Creature — Angel Artificer",
        "{3}{R}{W}",
        "Whenever an Aura or Equipment you control is put into a graveyard from the battlefield, you may return that card to its owner's hand at the beginning of the next end step.",
    );
    let body = &tiana[0]["args"]["body"]["instructions"];
    assert_eq!(body[0]["kind"], "Effect");
    let delayed = found(body, "CreateDelayedTrigger")[0];
    assert_eq!(delayed["event"]["Turn"]["point"], "EndStepBegins");
    let choice = &delayed["body"]["instructions"][0];
    assert_eq!(choice["kind"], "Optional");
    assert_eq!(choice["args"]["decider"]["kind"], "AbilityController");
    let movement = found(choice, "Move")[0];
    assert!(movement["destination"].get("OwnersHand").is_some());
    assert_eq!(found(movement, "EventDestination").len(), 1);
    assert_eq!(found(movement, "InZone")[0]["zone"], "Graveyard");
}

#[test]
fn illegal_targets_exception_is_independent_of_the_exchange_and_fallback() {
    let normal = "When this creature enters, exchange control of this creature and up to one target creature an opponent controls. If you don't or can't make an exchange, sacrifice this creature.";
    let text = format!("{normal} This ability still resolves if its target becomes illegal.");
    let drake = read("Gilded Drake", "Creature — Drake", "{1}{U}", &text);
    let args = &drake[0]["args"];
    assert_eq!(args["resolution_exception"], "ResolveWithIllegalTargets");
    assert!(
        args["announcement"]["targets"][0]["count"]
            .get("UpTo")
            .is_some()
    );
    assert_eq!(found(args, "ExchangeControl").len(), 1);
    assert_eq!(
        found(args, "Sacrifice")[0]["objects"]["args"]["kind"],
        "Source"
    );

    let mut ordinary = drake.clone();
    ordinary[0]["args"]["resolution_exception"] = node!(null);
    let printed = printed_types(&ordinary, &["Creature"]);
    assert!(!printed.contains("still resolves"));
    assert!(printed.contains("don't or can't make an exchange"));
    assert_eq!(
        ordinary,
        read("Gilded Drake", "Creature — Drake", "{1}{U}", normal)
    );
    assert!(!canonical::same_trigger_except_event(
        &drake[0],
        &ordinary[0]
    ));
    let mut legacy = ordinary.clone();
    legacy[0]["args"]
        .as_object_mut()
        .unwrap()
        .remove("resolution_exception");
    assert_eq!(migrate::legacy_abilities(&legacy).unwrap(), ordinary);

    let mut untargeted = read(
        "Watcher",
        "Creature",
        "{U}",
        "When this creature enters, draw a card.",
    );
    untargeted[0]["args"]["resolution_exception"] = args["resolution_exception"].clone();
    assert!(validate_abilities(&untargeted).is_err());
}

#[test]
fn replacing_card_types_preserves_abilities_unless_explicitly_removed() {
    let vraska = read(
        "Vraska, the Silencer",
        "Legendary Creature — Gorgon Assassin",
        "{1}{B}{G}",
        r#"Whenever a nontoken creature an opponent controls dies, you may pay {1}. If you do, return that card to the battlefield tapped under your control. It's a Treasure artifact with "{T}, Sacrifice this artifact: Add one mana of any color," and it loses all other card types."#,
    );
    let changes = found(&vraska, "Changes")[0];
    // The artifact types of the card go as well (CR 205.1a): it is only a Treasure.
    assert_eq!(
        found(changes, "Subtypes"),
        [&node!({"Replace":{"Artifact":["Treasure"]}})]
    );
    assert_eq!(found(changes, "SetCardTypes"), [&node!(["Artifact"])]);
    assert_eq!(found(changes, "GrantAbility").len(), 1);
    assert!(found(changes, "RemoveAllAbilities").is_empty());

    let explicit = read(
        "Transmute",
        "Sorcery",
        "{2}{B}",
        r#"Target creature becomes a Treasure artifact with "{T}, Sacrifice this artifact: Add one mana of any color" and loses all other card types and abilities."#,
    );
    assert_eq!(found(&explicit, "RemoveAllAbilities").len(), 1);
}
