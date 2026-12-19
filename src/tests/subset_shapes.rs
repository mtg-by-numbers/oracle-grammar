//! Conjunction splits are ruled out by the root shape a subset would have, so that
//! prediction must name exactly the shape of the record [`subset`] builds.
use crate::functions::{subset, subset_shape};
use crate::model::value::{Value, node};
use crate::pattern::root_shapes::of_value;

fn items() -> Vec<Value> {
    vec![
        node!({"kind": "CardType", "args": "Creature"}),
        node!({"kind": "Tapped"}),
        node!({"power": 1, "toughness": 2}),
        node!([1, 2]),
        node!(3),
    ]
}

/// Every subset's predicted shape, checked against the built record.
fn check(items: &[Value]) {
    for mask in 0..(1usize << items.len()) {
        let built = subset(items, mask, true);
        if let Some(predicted) = subset_shape(items, mask) {
            assert_eq!(
                Some(predicted),
                of_value(&built),
                "mask {mask:b} of {items:?}"
            );
        }
    }
}

#[test]
fn a_flat_subset_has_the_predicted_shape() {
    check(&items());
    assert!((0..1usize << items().len()).all(|mask| subset_shape(&items(), mask).is_some()));
}

#[test]
fn a_symbol_or_a_word_keeps_every_subset_a_list() {
    let mut items = items();
    items.push(node!({"$sym": "source", "args": []}));
    items.push(node!("$self"));
    check(&items);
}

#[test]
fn a_nested_conjunction_is_left_to_the_built_record() {
    let mut items = items();
    items.push(node!({"kind": "AllOf", "args": [{"kind": "Tapped"}]}));
    items.push(node!({"kind": "Any"}));
    check(&items);
}
