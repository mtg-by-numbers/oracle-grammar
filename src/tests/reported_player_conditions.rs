//! Prevention, bound life totals, play permissions and personal turns (#152–155).
use super::node;
use super::reported_reader_corrections::{found, read};

#[test]
fn prevention_can_cover_damage_from_one_source_to_several_recipients() {
    let winter = read(
        "Cover of Winter",
        "Snow Enchantment",
        "{2}{W}",
        "If a creature would deal combat damage to you and/or one or more creatures you control, prevent X of that damage, where X is the number of age counters on this enchantment.",
    );
    let purists = read(
        "Hedron-Field Purists",
        "Creature — Human Cleric",
        "{2}{W}",
        "If a source would deal damage to you or a creature you control, prevent 1 of that damage.",
    );
    let shared = found(&winter, "Damage");
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0]["grouping"], "Source");
    assert_eq!(shared[0]["subject"], "Source");
    assert_eq!(found(&purists, "Damage")[0]["grouping"], "SourceRecipient");
}

#[test]
fn both_pump_operands_use_the_starting_life_of_each_counted_opponent() {
    let anya = read(
        "Anya, Merciless Angel",
        "Legendary Creature — Angel",
        "{3}{R}{W}",
        "Anya gets +3/+3 for each opponent whose life total is less than half their starting life total.",
    );
    let pump = found(&anya, "Pump")[0];
    for stat in ["power", "toughness"] {
        let predicate = found(&pump[stat], "Matching")[0];
        let player = &found(predicate, "PlayerNumber")[0]["player"];
        assert_eq!(*player, node!({"kind":"Bound","args":predicate["binding"]}));
        assert_eq!(found(predicate, "StartingLife"), [player]);
    }
}

#[test]
fn owner_can_play_the_land_face_without_paying_the_spell_surcharge() {
    let zero = read(
        "Zero, Incorporeal Sensate",
        "Legendary Artifact Creature — Medusan Scientist",
        "{1}{W/B}{W/B}",
        "Lifelink\nWhen Zero enters, look at target opponent's hand. You may exile a nonland card from it. For as long as that card remains exiled, its owner may play it. A spell cast this way costs {2} more to cast.",
    );
    let effect = found(&zero, "CreateContinuousEffect")[0];
    let exiled = &effect["duration"]["WhileExiled"];
    assert_eq!(exiled["kind"], "Result");
    assert_eq!(exiled["args"]["phase"], "After");
    assert_eq!(found(&effect["affected"], "OwnerOf"), [exiled]);
    let permissions = found(effect, "PlayPermission");
    assert_eq!(permissions.len(), 2);
    for permission in &permissions {
        assert_eq!(permission["cards"]["args"], *exiled);
        assert_eq!(permission["origins"], node!(["Exile"]));
    }
    let action = |kind: &str| permissions.iter().find(|p| p["action"] == kind).unwrap();
    assert_eq!(action("PlayLand")["terms"]["cost"], "Normal");
    let cost = &action("CastSpell")["terms"]["cost"]["Additional"];
    assert_eq!(found(cost, "Mana"), [&node!([{"Generic":2}])]);
}

#[test]
fn personal_turn_windows_test_whose_turn_it_is_and_how_many_they_began() {
    let avenger = read(
        "Serra Avenger",
        "Creature — Angel",
        "{W}{W}",
        "You can't cast Serra Avenger during your first, second, or third turns of the game.",
    );
    let town = read(
        "Starting Town",
        "Land — Town",
        "",
        "This land enters tapped unless it's your first, second, or third turn of the game.",
    );
    let crossroads = read(
        "Captivating Crossroads",
        "Land",
        "",
        "During your first three turns of the game, this land enters tapped if you were the starting player.",
    );
    let permitted = found(&avenger, "Require")[0];
    assert_eq!(permitted["kind"], "Not");
    assert_eq!(*permitted, found(&town, "If")[0]["condition"]);
    let tapped = &found(&crossroads, "If")[0]["condition"];
    assert_eq!(found(tapped, "PlayerState")[0]["state"], "StartingPlayer");
    for window in [&permitted["args"], tapped] {
        assert_eq!(window["kind"], "AllOf");
        let active = found(window, "PlayerIsActive")[0];
        assert_eq!(active["kind"], "AbilityController");
        let count = found(window, "PlayerNumber")[0];
        assert_eq!(count["number"], "TurnsBegun");
        assert_eq!(count["player"], *active);
    }
}
