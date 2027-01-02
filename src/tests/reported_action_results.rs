//! What happened, who acted, and which objects a later instruction can use.
use super::reported_reader_corrections::{found, read};
use super::{Value, compositional, node, printed, printed_types};

fn checks_result(steps: &Value, effect: &Value) {
    assert_eq!(effect["kind"], "Effect");
    assert_eq!(steps[1]["kind"], "If");
    assert_eq!(
        steps[1]["args"]["condition"],
        node!({"kind":"Compare","args":{
            "left":{"kind":"Performed","args":effect["args"]["result"]},
            "test":{"kind":"Compare","args":{"comparison":"Greater","value":{"kind":"Constant","args":0}}}
        }})
    );
    assert!(found(steps, "PayCost").is_empty());
}

#[test]
fn destruction_is_optional_but_life_depends_on_success_even_after_redirection() {
    let frame = compositional(
        "When this creature enters, you may destroy another target creature. If a creature is destroyed this way, you gain life equal to its toughness.",
    );
    let steps = &frame[0]["args"]["body"]["instructions"];
    assert_eq!(steps[0]["kind"], "Optional");
    assert_eq!(steps[0]["args"]["decider"]["kind"], "AbilityController");
    let effect = &steps[0]["args"]["body"]["instructions"][0];
    checks_result(steps, effect);
    let destroy = &effect["args"]["operation"];
    assert_eq!(destroy["kind"], "Destroy");
    let stat = found(&steps[1], "ObjectProperty")[0];
    assert_eq!(stat["information"], "CurrentOrLastKnown");
    assert_eq!(stat["property"], "Toughness");
    assert_eq!(stat["object"], destroy["args"]["objects"]["args"]);

    let choice = compositional(
        "Whenever this creature attacks and isn't blocked, you may destroy target artifact defending player controls. If you do, this creature assigns no combat damage this turn.",
    );
    assert_eq!(found(&choice, "PaymentChosen").len(), 1);
    assert!(found(&choice, "Performed").is_empty());
}

#[test]
fn only_the_countered_spells_controller_gets_the_offer() {
    let frame = compositional(
        "Counter target spell. If that spell is countered this way, its controller may put a creature card from their hand onto the battlefield.",
    );
    let steps = &frame[0]["args"]["body"]["instructions"];
    checks_result(steps, &steps[0]);
    let counter = &steps[0]["args"]["operation"];
    assert_eq!(counter["kind"], "Counter");
    let offer = &steps[1]["args"]["then"]["instructions"][0];
    assert_eq!(offer["kind"], "Optional");
    let who = &offer["args"]["decider"];
    assert_eq!(who["kind"], "ControllerOf");
    assert_eq!(who["args"], counter["args"]["objects"]["args"]);
    let choose = found(offer, "ChooseObjects")[0];
    assert_eq!(&choose["player"], who);
    assert_eq!(
        &choose["objects"]["args"]["scope"]["Players"]["players"]["args"],
        who
    );
    let put = found(offer, "Move")[0];
    assert_eq!(
        &put["destination"]["Battlefield"]["controller"]["Player"],
        who
    );
}

#[test]
fn a_pair_of_land_types_sets_the_type_and_preserves_the_options() {
    let mut ability =
        compositional("{T}: Target land becomes a Plains or an Island until end of turn.");
    assert_eq!(found(&ability, "ChosenType")[0]["mode"], "Set");
    let steps = &mut ability[0]["args"]["body"]["instructions"];
    let options = &mut steps[0]["args"]["operation"]["args"]["terms"]["options"];
    assert_eq!(options[0]["args"]["form"], "Plains");
    assert_eq!(options[1]["args"]["form"], "Island");
    options[0]["args"]["form"] = node!("Forest");
    let text = printed(&ability);
    assert!(text.contains("a Forest or an Island"), "{text}");

    let additive = compositional(
        "{T}: Until end of turn, target land you control becomes the basic land type of your choice in addition to its other types.",
    );
    assert_eq!(found(&additive, "ChosenType")[0]["mode"], "Add");
}

#[test]
fn an_unattached_grantor_supplies_it_but_the_creature_keeps_the_ability() {
    for (actor, source) in [
        ("It", "GrantingObject"),
        ("Context example", "GrantingObject"),
        ("This creature", "Source"),
    ] {
        let mut frame = compositional(&format!(
            r#"Equipped creature has "{{T}}, Unattach Context example: {actor} deals 1 damage to any target. Return Context example to its owner's hand.""#
        ));
        let grant = &mut frame[0]["args"]["changes"][0]["args"];
        assert_eq!(grant["kind"], "Activated");
        let cost = &grant["args"]["cost"]["parts"][1]["Unattach"];
        assert_eq!(cost["kind"], "GrantingObject");
        assert_eq!(
            grant["args"]["announcement"]["targets"][0]["kind"],
            "DamageRecipient"
        );
        let steps = &grant["args"]["body"]["instructions"];
        assert_eq!(
            &steps[1]["args"]["operation"]["args"]["objects"]["args"],
            cost
        );
        let damage = &mut grant["args"]["body"]["instructions"][0]["args"]["operation"];
        assert_eq!(damage["args"]["source"]["kind"], source);
        damage["args"]["amount"]["args"] = node!(4);
        let text = printed_types(&frame, &["Artifact"]);
        assert!(text.contains("4 damage"), "{text}");
    }
}

#[test]
fn destruction_is_global_but_only_arrivals_in_your_graveyard_return() {
    let frame = read(
        "Cleansing Meditation",
        "Sorcery",
        "{1}{W}{W}",
        "Destroy all enchantments.\nThreshold — If there are seven or more cards in your graveyard, instead destroy all enchantments, then return all cards in your graveyard destroyed this way to the battlefield.",
    );
    let branch = found(&frame, "If")[0];
    let steps = &branch["then"]["instructions"];
    let first = &steps[0]["args"];
    assert_eq!(
        first["operation"],
        branch["otherwise"]["instructions"][0]["args"]["operation"]
    );
    assert_eq!(
        first["operation"]["args"]["objects"]["args"]["scope"]["Shared"],
        "Battlefield"
    );
    let movement = found(steps, "Move")[0];
    assert_eq!(
        movement["objects"],
        node!({"kind":"Matching","args":{
            "objects":{"kind":"Transition","args":{"result":first["result"],"phase":"After"}},
            "filter":{"kind":"InZone","args":{"Players":{"zone":"Graveyard","players":{"kind":"One","args":{"kind":"AbilityController"}}}}}
        }})
    );
    assert_eq!(
        movement["destination"]["Battlefield"]["controller"],
        "Owner"
    );
}

/// "This main phase" names no phase when the spell resolves in another one, so the anchor keeps
/// the word. The attack restriction reads the phase that was added.
#[test]
fn a_combat_phase_after_this_main_phase_keeps_its_anchor() {
    let abilities = read(
        "Example",
        "Sorcery",
        "{4}{R}",
        "Choose two target creatures. Untap them. After this main phase, there is an additional combat phase. Only the chosen creatures can attack during that combat phase.",
    );
    let phases = found(&abilities, "AddPhases");
    assert_eq!(phases.len(), 1);
    assert_eq!(phases[0]["anchor"], "AfterCurrentMainPhase");
    assert_eq!(phases[0]["phases"], "Combat");
    assert_eq!(phases[0]["count"], node!({"kind":"Constant","args":1}));
    assert!(found(&abilities, "AdditionalPhase").is_empty());
    let steps = found(&abilities, "Effect");
    let added = steps
        .iter()
        .find(|step| step["operation"]["kind"] == "AddPhases")
        .unwrap();
    assert_eq!(
        found(&abilities, "OnlyAttackers")[0]["during"],
        added["result"]
    );
}
