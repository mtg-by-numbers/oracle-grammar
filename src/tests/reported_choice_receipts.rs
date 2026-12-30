//! Choice, movement, observation and use limits in reports #182–185.
use super::reported_reader_corrections::{found, read};
use super::{node, printed_types};

#[test]
fn discarded_card_must_reach_your_graveyard_to_pay_for_the_copy() {
    let a = read(
        "Leonardo da Vinci",
        "Legendary Creature — Human Artificer",
        "{2}{U}",
        "{2}{U}, {T}: Draw a card, then discard a card. If the discarded card was an artifact card, exile it from your graveyard. If you do, create a token that's a copy of it, except it's a 0/2 Thopter artifact creature with flying in addition to its other types.",
    );
    let steps = &a[0]["args"]["body"]["instructions"];
    assert_eq!(steps[1]["args"]["operation"]["kind"], "Discard");
    let discarded = &steps[1]["args"]["result"];
    let branch = &steps[2]["args"];
    let test = &branch["condition"];
    assert_eq!(found(test, "CardType")[0], "Artifact");
    assert_eq!(
        found(test, "Transition")[0],
        &node!({"result":discarded,"phase":"Before"})
    );

    let then = &branch["then"]["instructions"];
    let cost = found(&then[0], "PayCost")[0];
    assert_eq!(cost["optional"], false);
    let exile = found(cost, "Move")[0];
    assert!(exile["destination"].get("Exile").is_some());
    let selection = &exile["selections"][0];
    assert_eq!(
        selection["choose"],
        node!({"Exactly":{"kind":"Constant","args":1}})
    );
    let eligible = found(selection, "Matching")[0];
    assert_eq!(
        eligible["filter"],
        node!({"kind":"OwnedBy","args":{"kind":"One","args":{"kind":"AbilityController"}}})
    );
    let zone = found(eligible, "InZone")[0];
    assert_eq!(zone["zone"], "Graveyard");
    assert_eq!(
        zone["objects"],
        node!({"kind":"One","args":{"kind":"Result","args":{"result":discarded,"phase":"After","index":0}}})
    );

    let paid = &then[0]["args"]["result"];
    let followup = &then[1]["args"];
    assert_eq!(
        followup["condition"],
        node!({"kind":"PaymentChosen","args":paid})
    );
    let copy = found(&followup["then"], "Copy")[0];
    assert_eq!(
        found(&copy["object"], "CostObjects")[0],
        &node!({"payment":{"Resolution":paid},"component":[0],"view":"Performed","phase":"After"})
    );
}

#[test]
fn simple_discard_and_group_exile_have_different_sources() {
    let loot = read(
        "Example",
        "Sorcery",
        "{U}",
        "Draw a card, then discard a card.",
    );
    assert_eq!(found(&loot, "Draw").len(), 1);
    assert_eq!(found(&loot, "Discard").len(), 1);
    assert!(found(&loot, "PayCost").is_empty());
    let a = read(
        "Conspiracy Theorist",
        "Creature — Human Shaman",
        "{1}{R}",
        "Whenever you discard one or more nonland cards, you may exile one of them from your graveyard. If you do, you may cast it this turn.",
    );
    let payment = found(&a, "PayCost")[0];
    assert_eq!(payment["optional"], true);
    let zone = found(payment, "InZone")[0];
    assert_eq!(zone["objects"]["kind"], "EventGroup");
    assert_eq!(zone["zone"], "Graveyard");
}

#[test]
fn only_combat_removal_depends_on_the_revealed_card() {
    let a = read(
        "Lost in the Woods",
        "Enchantment",
        "{3}{G}{G}",
        "Whenever a creature attacks you or a planeswalker you control, reveal the top card of your library. If it's a Forest card, remove that creature from combat. Then put the revealed card on the bottom of your library.",
    );
    let steps = &found(&a, "Triggered")[0]["body"]["instructions"];
    assert_eq!(steps.as_array().unwrap().len(), 3);
    assert_eq!(steps[0]["args"]["operation"]["kind"], "Reveal");
    let observed = node!({"kind":"Observed","args":steps[0]["args"]["result"]});
    let branch = found(&steps[1], "If")[0];
    let matches = found(&branch["condition"], "Matching")[0];
    assert_eq!(matches["objects"], observed);
    assert_eq!(matches["filter"], node!({"kind":"Subtype","args":"Forest"}));
    assert_eq!(
        found(&branch["then"], "RemoveFromCombat")[0]["object"]["kind"],
        "EventSubject"
    );
    assert!(found(branch, "Move").is_empty());
    assert_eq!(branch["otherwise"]["instructions"], node!([]));
    let bottom = found(&steps[2], "Move")[0];
    assert_eq!(bottom["objects"], observed);
    assert_eq!(bottom["destination"]["Library"]["position"], "Bottom");
    assert_eq!(found(steps, "Take").len(), 1);
}

#[test]
fn the_other_creature_is_relative_to_the_choice_even_if_sacrifice_fails() {
    let mut a = read(
        "Retribution",
        "Sorcery",
        "{2}{R}{R}",
        "Choose two target creatures controlled by the same opponent. That player chooses and sacrifices one of those creatures. Put a -1/-1 counter on the other.",
    );
    let target = &a[0]["args"]["announcement"]["targets"][0];
    assert_eq!(
        target["count"],
        node!({"Exactly":{"kind":"Constant","args":2}})
    );
    assert_eq!(
        target["constraints"],
        node!([{"CommonProperty":"Controllers"}])
    );
    let legal = node!({"kind":"Targets","args":target["slot"]});
    let steps = &mut a[0]["args"]["body"]["instructions"];
    let choice = found(&steps[0], "ChooseObjects")[0];
    assert_eq!(choice["objects"], legal);
    assert_eq!(
        choice["player"],
        node!({"kind":"PlayerOrControllerOf","args":{"kind":"Objects","args":legal}})
    );
    assert_eq!(
        choice["count"],
        node!({"AsManyAsCan":{"kind":"Constant","args":1}})
    );
    let id = steps[0]["args"]["result"].clone();
    let selected = node!({"kind":"Selected","args":id});
    let branch = &mut steps[1]["args"];
    assert_eq!(
        branch["condition"]["args"]["left"],
        node!({"kind":"CountObjects","args":selected})
    );
    assert_eq!(
        branch["condition"]["args"]["test"],
        node!({"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"Constant","args":1}}})
    );
    assert_eq!(branch["otherwise"]["instructions"], node!([]));
    let actions = &mut branch["then"]["instructions"];
    let sacrifice = found(&actions[0], "Sacrifice")[0];
    assert_eq!(
        sacrifice["players"],
        node!({"kind":"One","args":{"kind":"Performer","args":id}})
    );
    assert_eq!(sacrifice["objects"], selected);
    assert!(sacrifice["choose"].is_null());
    let counter = &mut actions[1]["args"]["operation"]["args"]["placements"][0];
    assert_eq!(
        counter["recipients"],
        node!({"kind":"Objects","args":{"kind":"Unselected","args":id}})
    );
    assert_eq!(counter["kind"], node!({"PowerToughness":[-1,-1]}));
    counter["kind"] = node!({"PowerToughness":[1,1]});
    let printed = printed_types(&a, &["Sorcery"]);
    assert!(
        printed.ends_with("Put a +1/+1 counter on the other."),
        "{printed}"
    );
}

#[test]
fn a_mandatory_look_does_not_spend_the_once_per_turn_cast() {
    let text = "Whenever you scry or surveil, look at the top card of your library. You may cast that card without paying its mana cost. Do this only once each turn.";
    for suffix in ["", " (Look at the card after you scry or surveil.)"] {
        let a = read(
            "Planetarium of Wan Shi Tong",
            "Legendary Artifact",
            "{6}",
            &format!("{text}{suffix}"),
        );
        let trigger = found(&a, "Triggered")[0];
        assert!(trigger["limits"]["per_turn"].is_null());
        let steps = &trigger["body"]["instructions"];
        assert_eq!(steps.as_array().unwrap().len(), 2);
        assert_eq!(steps[0]["args"]["operation"]["kind"], "LookAt");
        let look = found(&steps[0], "LookAt")[0];
        assert_eq!(look["player"]["kind"], "AbilityController");
        let offer = found(&steps[1], "PlayersDo")[0];
        assert_eq!(offer["players"]["args"], look["player"]);
        assert_eq!(offer["optional"], true);
        assert_eq!(offer["once_each_turn"], true);
        assert_eq!(found(steps, "PlayersDo").len(), 1);
        assert!(found(steps, "Optional").is_empty());
        assert!(found(offer, "LookAt").is_empty());
        let cast = found(offer, "PlayCards")[0];
        assert_eq!(cast["action"], "CastSpell");
        assert_eq!(cast["terms"]["cost"], "Free");
        assert_eq!(
            cast["cards"],
            node!({"kind":"Observed","args":steps[0]["args"]["result"]})
        );
    }
}
