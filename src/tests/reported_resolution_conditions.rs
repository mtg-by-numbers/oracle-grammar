//! Zone order, damage results, choices and shield use in reports #146–150.
use super::reported_reader_corrections::{found, read};
use super::{node, printed_types, validate_abilities};
use crate::traverse::replace;

#[test]
fn directly_above_tests_the_neighbor_before_filtering() {
    for mut abilities in [
        read(
            "Death Spark",
            "Instant",
            "{R}",
            "Death Spark deals 1 damage to any target.\nAt the beginning of your upkeep, if this card is in your graveyard with a creature card directly above it, you may pay {1}. If you do, return this card to your hand.",
        ),
        read(
            "Krovikan Horror",
            "Creature — Horror Spirit",
            "{3}{B}",
            "At the beginning of the end step, if this card is in your graveyard with a creature card directly above it, you may return this card to your hand.\n{1}, Sacrifice a creature: This creature deals 1 damage to any target.",
        ),
    ] {
        assert!(found(&abilities, "GraveyardPosition").is_empty());
        let neighbor = found(&abilities, "GraveyardDirectlyAbove");
        assert_eq!(neighbor.len(), 1);
        assert_eq!(
            *neighbor[0],
            node!({
                "card":{"kind":"Source"}, "player":{"kind":"AbilityController"},
                "above":{"kind":"CardType","args":"Creature"}
            })
        );
        let current = neighbor[0].clone();
        let mut invalid = current.clone();
        invalid["card"] = node!({"kind":"Target","args":{"slot":91,"index":0}});
        replace(&mut abilities, &current, &invalid);
        assert!(validate_abilities(&abilities).is_err());
    }
    let shadow = read(
        "Nether Shadow",
        "Creature — Spirit",
        "{B}{B}",
        "Haste\nAt the beginning of your upkeep, if this card is in your graveyard with three or more creature cards above it, you may put this card onto the battlefield.",
    );
    assert!(found(&shadow, "GraveyardDirectlyAbove").is_empty());
    assert_eq!(
        found(&shadow, "GraveyardPosition")[0]["amount"],
        node!({"kind":"Constant","args":3})
    );
}

#[test]
fn control_changes_only_when_the_targets_shield_is_used() {
    let mut a = read(
        "Debt of Loyalty",
        "Instant",
        "{1}{W}{W}",
        "Regenerate target creature. You gain control of that creature if it regenerates this way.",
    );
    assert!(found(&a, "PayCost").is_empty());
    let steps = a[0]["args"]["body"]["instructions"].as_array().unwrap();
    assert_eq!(steps.len(), 1);
    let op = &steps[0]["args"]["operation"];
    assert_eq!(op["kind"], "WithReflexive");
    let shield = &op["args"];
    assert_eq!(shield["when"], "Regenerates");
    assert_eq!(shield["action"]["kind"], "CreateRegenerationShields");
    let effect = found(&shield["body"], "CreateContinuousEffect")[0];
    assert_eq!(
        shield["action"]["args"]["objects"],
        effect["affected"]["Objects"]
    );
    assert_eq!(
        effect["changes"],
        node!([{"kind":"SetController","args":{"kind":"AbilityController"}}])
    );
    assert_eq!(effect["duration"], "Indefinite");
    let mut invalid = a.clone();
    let mut destruction = shield["action"].clone();
    destruction["kind"] = node!("Destroy");
    destruction["args"]["regeneration"] = node!(true);
    replace(&mut invalid, &shield["action"], &destruction);
    assert!(validate_abilities(&invalid).is_err());

    let mut invalid = a.clone();
    let mut unbound = effect.clone();
    unbound["affected"]["Objects"]["args"]["args"]["slot"] = node!(91);
    replace(&mut invalid, effect, &unbound);
    assert!(validate_abilities(&invalid).is_err());
    replace(
        &mut a,
        &node!({"kind":"CardType","args":"Creature"}),
        &node!({"kind":"CardType","args":"Land"}),
    );
    assert_eq!(
        printed_types(&a, &["Instant"]),
        "Regenerate target land. You gain control of that land if it regenerates this way."
    );
}
