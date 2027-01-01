//! Reported ownership, damage, casting and reveal bindings (#186–189).
use super::reported_reader_corrections::{found, read};
use super::{node, printed_types};

#[test]
fn removing_a_counter_distinguishes_control_from_ownership() {
    let a = read(
        "Rift Elemental",
        "Creature — Elemental",
        "{R}",
        "{1}{R}, Remove a time counter from a permanent you control or suspended card you own: This creature gets +2/+0 until end of turn.",
    );
    let alternatives = &a[0]["args"]["cost"]["parts"][1]["Choice"];
    assert_eq!(alternatives.as_array().unwrap().len(), 2);
    let you = node!({"kind":"AbilityController"});
    let one = node!({"Exactly":{"kind":"Constant","args":1}});
    for alternative in alternatives.as_array().unwrap() {
        let removal = &alternative["parts"][0]["RemoveCounters"]["removals"][0];
        assert_eq!(removal["player"], you);
        assert_eq!(removal["selection"], node!({"player":you,"count":one}));
        assert_eq!(removal["kind"], node!({"Named":"TimeCounter"}));
        assert_eq!(removal["amount"], node!({"Count":one}));
    }
    let players = node!({"kind":"One","args":you});
    assert_eq!(
        found(&alternatives[0], "Zone")[0],
        &node!({"scope":{"Shared":"Battlefield"},"kind":"Permanent",
            "filter":{"kind":"ControlledBy","args":players}})
    );
    assert_eq!(
        found(&alternatives[1], "Zone")[0],
        &node!({"scope":{"Shared":"Exile"},"kind":"Card",
            "filter":{"kind":"AllOf","args":[{"kind":"State","args":"Suspended"},
                {"kind":"OwnedBy","args":players}]}})
    );
}

#[test]
fn milling_per_point_is_distinct_from_milling_per_source() {
    let text = "Whenever one or more Rogues you control deal combat damage to a player, that player mills a card for each 1 damage dealt to them. If the player mills at least one creature card this way, you draw a card.";
    let mut a = read(
        "Anowon, the Ruin Thief",
        "Legendary Creature — Vampire Rogue",
        "{2}{U}{B}",
        text,
    );
    let trigger = &mut a[0]["args"];
    let damage = &trigger["event"]["Damage"];
    assert_eq!(damage["grouping"], "Recipient");
    assert_eq!(damage["kind"], "Combat");
    assert_eq!(damage["recipients"]["Players"]["kind"], "All");
    assert_eq!(
        damage["sources"],
        node!({"kind":"AllOf","args":[
        {"kind":"Subtype","args":"Rogue"},
        {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]})
    );
    let steps = &mut trigger["body"]["instructions"];
    let mill = found(&steps[0], "Mill")[0];
    assert_eq!(
        mill["players"],
        node!({"kind":"One","args":{"kind":"EventSubject"}})
    );
    assert_eq!(mill["amount"], node!({"kind":"EventAmount"}));
    let condition = &steps[1]["args"]["condition"];
    let filtered = found(condition, "Matching")[0];
    assert_eq!(
        filtered["filter"],
        node!({"kind":"CardType","args":"Creature"})
    );
    assert_eq!(
        filtered["objects"],
        node!({"kind":"Transition","args":{
        "result":steps[0]["args"]["result"],"phase":"After"}})
    );
    let draw = found(&steps[1]["args"]["then"], "Draw")[0];
    assert_eq!(draw["players"]["args"]["kind"], "AbilityController");
    assert_eq!(draw["amount"], node!({"kind":"Constant","args":1}));

    let source_text = text.replace("1 damage dealt to them", "of those Rogues");
    let by_source = read(
        "Anowon, the Ruin Thief",
        "Legendary Creature — Vampire Rogue",
        "{2}{U}{B}",
        &source_text,
    );
    steps[0]["args"]["operation"]["args"]["amount"] = node!({"kind":"CountObjects","args":{
        "kind":"Matching","args":{"objects":{"kind":"Damage","args":"Source"},
        "filter":{"kind":"Subtype","args":"Rogue"}}}});
    assert_eq!(a, by_source);
    let printed = printed_types(&a, &["Creature"]);
    assert!(printed.contains("for each of those Rogues"), "{printed}");
}

#[test]
fn the_free_cast_of_a_linked_target_is_available_this_turn() {
    let a = read(
        "Quintorius, Loremaster",
        "Legendary Creature — Elephant Cleric",
        "{3}{R}{W}",
        "{1}{R}{W}, {T}, Sacrifice a Spirit: Choose target card exiled with Quintorius. You may cast that card this turn without paying its mana cost. If that spell would be put into a graveyard, put it on the bottom of its owner's library instead.",
    );
    let activation = &a[0]["args"];
    let target = &activation["announcement"]["targets"][0];
    assert_eq!(
        target["kind"],
        node!({"Object":{"kind":"Card","zones":["Exile"]}})
    );
    assert_eq!(
        target["filter"],
        node!({"kind":"ExiledWith","args":{"kind":"Source"}})
    );
    let body = &activation["body"];
    assert!(found(body, "Optional").is_empty());
    assert!(found(body, "PlayCards").is_empty());
    let effect = found(body, "CreateContinuousEffect")[0];
    assert_eq!(
        effect["affected"]["Players"]["args"]["kind"],
        "AbilityController"
    );
    assert_eq!(effect["duration"], "EndOfTurn");
    let permission = found(effect, "PlayPermission")[0];
    assert_eq!(permission["origins"], node!(["Exile"]));
    assert_eq!(permission["action"], "CastSpell");
    assert_eq!(
        permission["cards"],
        node!({"kind":"One","args":{"kind":"Target",
        "args":{"slot":target["slot"],"index":0}}})
    );
    assert_eq!(permission["terms"]["cost"], "Free");
    assert_eq!(permission["terms"]["flash"], false);
    assert_eq!(permission["terms"]["then"], "OwnersLibraryBottom");

    let kylox = read(
        "Kylox's Voltstrider",
        "Artifact — Vehicle",
        "{1}{U}{R}",
        "Whenever this Vehicle attacks, you may cast an instant or sorcery spell from among cards exiled with it. If that spell would be put into a graveyard, put it on the bottom of its owner's library instead.",
    );
    assert!(found(&kylox, "PlayPermission").is_empty());
    let play = found(found(&kylox, "Optional")[0], "PlayCards")[0];
    assert_eq!(play["terms"]["cost"], "Normal");
    assert_eq!(play["terms"]["then"], permission["terms"]["then"]);
}

#[test]
fn a_revealed_pair_binds_both_moves_without_a_later_test() {
    let text = "When this creature enters, reveal the top two cards of your library. Put one of them into your hand and the other into your graveyard.";
    let a = read("Example", "Creature", "{1}{W}{U}", text);
    let trigger = &a[0]["args"];
    assert_eq!(trigger["announcement"]["targets"], node!([]));
    let steps = trigger["body"]["instructions"].as_array().unwrap();
    assert_eq!(steps.len(), 4);
    let reveal = found(&steps[0], "Reveal")[0];
    assert_eq!(
        found(reveal, "Take")[0]["count"],
        node!({"kind":"Constant","args":2})
    );
    let observation = node!({"kind":"Observed","args":steps[0]["args"]["result"]});
    let choice = found(&steps[1], "ChooseObjects")[0];
    assert_eq!(
        choice["objects"],
        node!({"kind":"InZone","args":{"objects":observation,"zone":"Library"}})
    );
    assert_eq!(choice["player"]["kind"], "AbilityController");
    assert_eq!(
        choice["count"],
        node!({"AsManyAsCan":{"kind":"Constant","args":1}})
    );
    let hand = found(&steps[2], "Move")[0];
    assert_eq!(
        hand["objects"],
        node!({"kind":"Selected","args":steps[1]["args"]["result"]})
    );
    assert!(hand["destination"].get("OwnersHand").is_some());
    let grave = found(&steps[3], "Move")[0];
    assert!(grave["destination"].get("OwnersGraveyard").is_some());
    let remaining = found(grave, "InZone")[0];
    assert_eq!(remaining["zone"], "Library");
    let difference = found(remaining, "Difference")[0];
    assert_eq!(difference["objects"], observation);
    let moved = node!({"kind":"Union","args":[{"kind":"Transition",
        "args":{"result":steps[2]["args"]["result"],"phase":"Before"}}]});
    assert_eq!(difference["excluding"], moved);

    let full = read(
        "Chrome Courier",
        "Artifact Creature — Thopter",
        "{1}{W}{U}",
        &format!("{text} If you put an artifact card into your hand this way, you gain 3 life."),
    );
    let continued = full[0]["args"]["body"]["instructions"].as_array().unwrap();
    assert_eq!(&continued[..4], steps);
    assert_eq!(
        found(&continued[4]["args"]["condition"], "Matching")[0]["objects"],
        moved
    );
    let look = read(
        "Example",
        "Creature",
        "{1}{W}{U}",
        &text.replace("reveal", "look at"),
    );
    let looked = look[0]["args"]["body"]["instructions"].as_array().unwrap();
    assert_eq!(looked[0]["args"]["operation"]["kind"], "LookAt");
    assert_eq!(&looked[1..], &steps[1..]);
}
