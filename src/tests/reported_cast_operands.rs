//! The entering object, required casting cost and proposed spell face (#173–175).
use super::reported_reader_corrections::{found, read};
use super::{Value, node, printed_types};

#[test]
fn entry_counters_count_mana_spent_on_the_entering_creature() {
    let coin = read(
        "Coin of Mastery",
        "Artifact",
        "{4}",
        "Each creature you control enters with an additional +1/+1 counter on it for each mana from an artifact source spent to cast it.",
    );
    let kalain = read(
        "Kalain, Reclusive Painter",
        "Legendary Creature — Human Elf Bard",
        "{B}{R}",
        "Other creatures you control enter with an additional +1/+1 counter on them for each mana from a Treasure spent to cast them.",
    );
    for (a, sources) in [
        (coin, node!({"kind":"CardType","args":"Artifact"})),
        (kalain, node!({"kind":"Subtype","args":"Treasure"})),
    ] {
        let replacement = found(&a, "Replacement")[0];
        let entrants = &replacement["event"]["Enter"]["objects"];
        assert_eq!(found(entrants, "CardType")[0], "Creature");
        assert_eq!(
            found(entrants, "ControlledBy")[0]["args"]["kind"],
            "AbilityController"
        );
        let counters = found(replacement, "AddCounters")[0];
        assert_eq!(counters["kind"], node!({"PowerToughness":[1,1]}));
        assert_eq!(
            counters["amount"],
            node!({"kind":"ManaSpentFrom","args":{
                "object":{"kind":"EventSubject"},"sources":sources
            }})
        );
    }
}

#[test]
fn surveilled_lands_play_normally_but_casting_requires_life() {
    let eye = read(
        "Eye of Duskmantle",
        "Creature — Eye",
        "{5}{B}{B}",
        "You may play lands and cast spells from among cards in your graveyard you've surveilled this turn. If you cast a spell this way, you pay life equal to its mana value rather than paying its mana cost.",
    );
    let permissions = found(&eye, "PlayPermission");
    let [land, spell] = permissions.as_slice() else {
        panic!("expected just one land play and one spell permission");
    };
    assert_eq!(land["action"], "PlayLand");
    assert_eq!(land["terms"]["cost"], "Normal");
    assert_eq!(spell["action"], "CastSpell");
    assert_eq!(
        spell["terms"]["cost"]["Alternate"]["args"]["parts"],
        node!(["LifeEqualToOwnManaValue"])
    );
    assert_eq!(land["cards"], spell["cards"]);
    assert_eq!(land["origins"], spell["origins"]);
    assert_eq!(spell["origins"], node!(["Graveyard"]));
    assert_eq!(
        found(&spell["cards"], "History")[0],
        &node!({"event":"Surveilled","window":"ThisTurn"})
    );
}

/// The original card must still be available for the fallback if no face
/// qualifies, or if the player declines the cast.
fn proposed_spell_test(a: &mut Value) -> &mut Value {
    let steps = &mut a[0]["args"]["body"]["instructions"];
    assert_eq!(steps[0]["args"]["operation"]["kind"], "ExileLibraryUntil");
    let cards = node!({"kind":"ExileUntilMatches","args":steps[0]["args"]["result"]});
    assert_eq!(steps[2]["kind"], "Effect");
    let fallback = found(&steps[2], "Move")[0];
    assert!(fallback["destination"].get("OwnersHand").is_some());
    let remaining = found(&fallback["objects"], "InZone")[0];
    assert_eq!(remaining["zone"], "Exile");
    assert_eq!(
        found(remaining, "Query")[0],
        &node!({"objects":cards,"index":0})
    );

    assert_eq!(steps[1]["kind"], "Optional");
    let play = &mut steps[1]["args"]["body"]["instructions"][0]["args"]["operation"];
    assert_eq!(play["kind"], "PlayCards");
    let play = &mut play["args"];
    assert_eq!(play["action"], "CastSpell");
    assert_eq!(play["terms"]["cost"], "Free");
    assert_eq!(play["cards"], cards);
    let filter = &mut play["terms"]["cast_filter"];
    assert_eq!(filter["kind"], "Property");
    assert_eq!(filter["args"]["property"], "ManaValue");
    let test = &mut filter["args"]["test"];
    assert_eq!(test["kind"], "Compare");
    &mut test["args"]
}

#[test]
fn bre_checks_the_announced_face_against_total_life_gained() {
    let mut a = read(
        "Bre of Clan Stoutarm",
        "Legendary Creature — Giant Warrior",
        "{2}{R}{W}",
        "At the beginning of your end step, if you gained life this turn, exile cards from the top of your library until you exile a nonland card. You may cast that card without paying its mana cost if the spell's mana value is less than or equal to the amount of life you gained this turn. Otherwise, put it into your hand.",
    );
    let test = proposed_spell_test(&mut a);
    assert_eq!(test["comparison"], "LessOrEqual");
    let history = found(test, "EventHistory")[0];
    assert_eq!(history["event"]["Player"]["event"], "GainsLife");
    assert_eq!(history["window"], "ThisTurn");
    assert_eq!(history["measure"], "TotalAmount");

    // At three, Expensive Taste (3) qualifies and Decadent Dragon (4) does not.
    test["value"] = node!({"kind":"Constant","args":3});
    let printed = printed_types(&a, &["Creature"]);
    assert!(
        printed.ends_with("less than or equal to 3. Otherwise, put it into your hand."),
        "{printed}"
    );
}

#[test]
fn solstice_checks_the_announced_face_strictly_below_the_mountain_count() {
    let mut a = read(
        "Solstice Revelations",
        "Instant — Lesson",
        "{2}{R}",
        "Exile cards from the top of your library until you exile a nonland card. You may cast that card without paying its mana cost if the spell's mana value is less than the number of Mountains you control. If you don't cast that card this way, put it into your hand.",
    );
    let test = proposed_spell_test(&mut a);
    assert_eq!(test["comparison"], "Less");
    let objects = found(test, "CountObjects")[0];
    assert_eq!(found(objects, "Subtype")[0], "Mountain");
    assert_eq!(
        found(objects, "ControlledBy")[0]["args"]["kind"],
        "AbilityController"
    );

    test["value"] = node!({"kind":"Constant","args":3});
    let printed = printed_types(&a, &["Instant"]);
    assert!(
        printed
            .ends_with("less than 3. If you don't cast that card this way, put it into your hand."),
        "{printed}"
    );
}
