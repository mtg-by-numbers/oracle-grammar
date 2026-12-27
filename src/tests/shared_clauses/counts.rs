//! `Any number of` is one count wherever targets are counted, and `other` targets right
//! after a target exclude that target. A group of them goes to their owners' hands.
use super::*;

fn first_target_count(reading: &Value) -> &Value {
    &reading[0]["args"]["announcement"]["targets"][0]["count"]
}

#[test]
fn any_number_of_targets_is_one_count_for_every_action() {
    for text in [
        "Destroy any number of target creatures.",
        "Untap any number of target creatures.",
        "Exile any number of target nonland permanents.",
    ] {
        let reading = compositional(text);
        assert_eq!(first_target_count(&reading), "AnyNumber", "{text}");
        assert_eq!(printed_types(&reading, &["Sorcery"]), text);
    }
}

#[test]
fn other_targets_contrast_with_a_prior_target_of_their_own_kind_or_else_the_source() {
    let other = |reading: &Value| reading[0]["args"]["announcement"]["targets"][1].clone();
    let not = |object: Value| node!({"kind":"Not","args":{"kind":"SameObject","args":object}});
    let text = "Destroy up to one target artifact or enchantment. Put a +1/+1 counter on \
                each of up to two other target creatures.";
    let reading = compositional(text);
    assert_eq!(
        other(&reading)["count"],
        node!({"UpTo":{"kind":"Constant","args":2}})
    );
    assert_eq!(
        other(&reading)["filter"]["args"][1],
        not(node!({"kind":"Source"}))
    );
    let same = "Tap up to one target creature. Put a +1/+1 counter on each of up to two \
                other target creatures.";
    let reading = compositional(same);
    let target = node!({"kind":"Target","args":{"slot":0,"index":0}});
    assert_eq!(other(&reading)["filter"]["args"][1], not(target));
}

#[test]
fn a_group_of_targets_returns_to_their_owners_hands() {
    let text = "Return any number of target creatures you control to their owners' hands.";
    let reading = compositional(text);
    assert_eq!(printed_types(&reading, &["Sorcery"]), text);
    let one = "Return target creature to its owner's hand.";
    assert_eq!(printed_types(&compositional(one), &["Sorcery"]), one);
}

/// An opponent whose one draw became two is still one opponent who drew: the two texts count
/// different things, players and cards.
#[test]
fn a_count_of_who_drew_is_not_a_count_of_cards_drawn() {
    let who = node!({"kind":"CountPlayers","args":{"kind":"Intersection","args":[
        {"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
        {"kind":"Matching","args":{"binding":0,"condition":{"kind":"Compare","args":{
            "left":{"kind":"CountObjects","args":{"kind":"MovedBy","args":{
                "result":0,"phase":"After","player":{"kind":"Bound","args":0}}}},
            "test":{"kind":"Compare","args":{"comparison":"Greater",
                "value":{"kind":"Constant","args":0}}}}}}}]}});
    for (text, amount) in [
        (
            "Each opponent draws a card, then you draw a card for each opponent who drew a card this way.",
            who,
        ),
        (
            "Each opponent draws a card. You draw a card for each card drawn this way.",
            node!({"kind":"Performed","args":0}),
        ),
    ] {
        let reading = compositional(text);
        printed(&reading);
        let second = reading
            .pointer("/0/args/body/instructions/1/args/operation/args")
            .unwrap();
        assert_eq!(second["amount"], amount, "{text}");
    }
}
