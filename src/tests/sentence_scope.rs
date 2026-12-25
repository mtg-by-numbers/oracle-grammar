//! What a word keeps meaning to the end of its sentence: "they" after a target an
//! opponent controls, "other" in a spell after a target, and a fronted duration.
use crate::model::value::{Value, node};

/// The one reading of these words, after proving that its print means the same.
fn read(types: &[&str], text: &str) -> Value {
    let engine = crate::test_support::engine();
    let types: Vec<_> = types.iter().map(ToString::to_string).collect();
    let rules = crate::parse::RuleSet::default();
    let parse = |text: &str| {
        engine
            .parse_without_types("Example", text, &types, &rules)
            .unwrap_or_else(|why| panic!("{text}: {why:?}"))
            .readings
    };
    let readings = parse(text);
    let [reading] = readings.as_slice() else {
        panic!("{text}: {} readings", readings.len());
    };
    let printed = engine
        .print_keyed("Example", reading, &types, &[])
        .unwrap()
        .unwrap_or_else(|| panic!("{text}: no print"));
    assert!(
        parse(&printed).contains(reading),
        "{text}: prints {printed}"
    );
    reading.clone()
}

fn all<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(fields) => {
            for (name, child) in fields {
                if name == key {
                    out.push(child);
                }
                all(child, key, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|child| all(child, key, out)),
        _ => {}
    }
}

fn target() -> Value {
    node!({"kind":"Target","args":{"slot":0,"index":0}})
}

/// The player who acts in the ability's last instruction.
fn last_player(reading: &Value) -> Value {
    let items = reading[0]["args"]["body"]["instructions"]
        .as_array()
        .unwrap();
    items.last().unwrap()["args"]["operation"]["args"]["players"]["args"].clone()
}

#[test]
fn they_after_a_target_an_opponent_controls_is_that_opponent() {
    let opponent = node!({"kind":"ControllerOf","args":target()});
    for (kind, text) in [
        (
            "Creature",
            "When this creature enters, if you control six or more lands, destroy target permanent an opponent controls. They create a Treasure token.",
        ),
        (
            "Creature",
            "Whenever this creature attacks, destroy target permanent an opponent controls. They lose 3 life.",
        ),
        (
            "Creature",
            "Whenever this creature attacks, destroy target permanent an opponent controls. That player loses 3 life.",
        ),
        (
            "Creature",
            "{T}: Destroy target permanent an opponent controls. They lose 3 life.",
        ),
        (
            "Sorcery",
            "Destroy target permanent an opponent controls. They create a Treasure token.",
        ),
    ] {
        assert_eq!(last_player(&read(&[kind], text)), opponent, "{text}");
    }
    // A player named by the text or by another object's event keeps the pronoun.
    let named = read(
        &["Creature"],
        "When this creature enters, target opponent loses 2 life. They discard a card.",
    );
    assert_eq!(last_player(&named), target());
    let damaged = read(
        &["Creature"],
        "Whenever this creature deals combat damage to a player, destroy target permanent an opponent controls. They lose 3 life.",
    );
    assert_eq!(last_player(&damaged), node!({"kind":"EventSubject"}));
}

fn left_out(reading: &Value) -> Vec<Value> {
    fn walk(value: &Value, out: &mut Vec<Value>) {
        if value["kind"] == "Not" && value["args"]["kind"] == "SameObject" {
            out.push(value["args"]["args"].clone());
        }
        match value {
            Value::Object(fields) => fields.values().for_each(|child| walk(child, out)),
            Value::Array(items) => items.iter().for_each(|child| walk(child, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(reading, &mut out);
    out
}

#[test]
fn other_permanents_in_a_spell_leave_out_its_target() {
    for text in [
        "Put a +1/+1 counter on target creature you control. If this spell was cast from a graveyard, also put a +1/+1 counter on each other creature you control.",
        "Put a +1/+1 counter on target creature you control. Put a +1/+1 counter on each other creature you control.",
        "Put a +1/+1 counter on target creature you control. Each other creature you control gets +1/+1 until end of turn.",
        "Destroy target creature you control. Destroy each other creature you control.",
    ] {
        assert_eq!(left_out(&read(&["Sorcery"], text)), [target()], "{text}");
    }
    // A permanent can be one of the creatures, so its own "other" still leaves it out.
    let ability = "{T}: Put a +1/+1 counter on target creature you control. Put a +1/+1 counter on each other creature you control.";
    assert_eq!(
        left_out(&read(&["Creature"], ability)),
        [node!({"kind":"Source"})]
    );
}

#[test]
fn a_leading_duration_covers_what_a_second_population_gains() {
    let durations = |kind: &str, text: &str| {
        let reading = read(&[kind], text);
        let mut found = Vec::new();
        all(&reading, "duration", &mut found);
        found.into_iter().cloned().collect::<Vec<_>>()
    };
    let turn = node!("EndOfTurn");
    for (kind, text) in [
        (
            "Creature",
            "Whenever this creature attacks while you control a creature with power 4 or greater, until end of turn, this creature gets +1/+0 and creatures you control gain trample.",
        ),
        (
            "Sorcery",
            "Until end of turn, target creature you control gets +1/+1 and creatures you control gain trample and haste.",
        ),
    ] {
        assert_eq!(
            durations(kind, text),
            [turn.clone(), turn.clone()],
            "{text}"
        );
    }
    // Without a leading duration, the grant is still an indefinite one.
    let alone = "Creatures you control gain indestructible. Take an extra turn after this one.";
    assert_eq!(durations("Sorcery", alone), [node!("Indefinite")]);
}
