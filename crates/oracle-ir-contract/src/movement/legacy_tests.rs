//! Compatibility arrivals read and write exactly as their Serde derives do.
use super::legacy::{EntrySpec, EntryState};
use crate::value::{Value, from_value, from_value_serde, node, to_value, to_value_serde};
use oracle_ir::tree::{FromTree, ToTree};
use serde::{Serialize, de::DeserializeOwned};

fn text(value: &Value) -> String {
    serde_json::to_string(value).unwrap()
}

fn agree<T: FromTree + ToTree + Serialize + DeserializeOwned>(value: &Value) -> bool {
    match (from_value::<T>(value), from_value_serde::<T>(value)) {
        (Ok(tree), Ok(serde)) => {
            let written = text(&to_value(&tree).unwrap());
            assert_eq!(written, text(&to_value_serde(&tree).unwrap()));
            assert_eq!(written, text(&to_value_serde(&serde).unwrap()));
            true
        }
        (Err(_), Err(_)) => false,
        (tree, serde) => panic!(
            "tree {:?}, serde {:?}: {}",
            tree.err(),
            serde.err(),
            text(value)
        ),
    }
}

#[test]
fn compatibility_arrivals_read_alike() {
    let object = node!({"kind":"EventSubject"});
    let entry = node!({"tapped":true,"counters":[],"states":[]});
    let states = [
        (node!("Transformed"), true),
        (node!({"FaceDown":null}), true),
        (node!({"Blocking":object}), true),
        (node!({"ExilePile":{"shuffled":true}}), true),
        (node!({"Attacking":{"or_planeswalker":false}}), true),
        (
            node!({"Attacking":{"player":null,"or_planeswalker":true,"extra":1}}),
            true,
        ),
        (
            node!({"Optional":{"decider":{"kind":"WardPayer"},"entry":entry}}),
            true,
        ),
        (node!({"Blocking":null}), false),
        (node!({"Prepared":1}), false),
        (node!("Blocking"), false),
        (node!({"Missing":null}), false),
        (node!({"Flipped":null,"FaceDown":null}), false),
    ];
    for (state, accepted) in &states {
        assert_eq!(agree::<EntryState>(state), *accepted, "{}", text(state));
    }
    let specs = [
        (
            node!({"tapped":false,"counters":[],"states":["Flipped"]}),
            true,
        ),
        (
            node!({"controller":null,"tapped":true,"counters":[],"states":[]}),
            true,
        ),
        (
            node!({"tapped":true,"counters":[],"states":[],"unknown":0}),
            true,
        ),
        (node!({"tapped":true,"counters":[]}), false),
    ];
    for (spec, accepted) in &specs {
        assert_eq!(agree::<EntrySpec>(spec), *accepted, "{}", text(spec));
    }
}
