use super::{Value, from_value_serde, node, to_value_serde};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[test]
fn canonical_order_and_budgets_match_existing_wire_rules() {
    let values: Vec<Value> = serde_json::from_str(
        r#"[null,false,true,1,10,-1,-10,1.0,1e-20,"x","x ","x\u0000","é",
            [],[1],[10],[1,0],["x"],[{}],{},{"a":1},{"a":10},
            {"a":1,"b":null},{"a":1,"c":"\t"},{"a\"":1}]"#,
    )
    .unwrap();
    let encoded: Vec<_> = values
        .iter()
        .map(|v| {
            let mut wire = v.to_json();
            wire.sort_all_objects();
            serde_json::to_string(&wire).unwrap()
        })
        .collect();
    for (i, value) in values.iter().enumerate() {
        assert_eq!(value.encoded_len(), encoded[i].len(), "{}", encoded[i]);
        for (j, other) in values.iter().enumerate() {
            assert_eq!(
                value.canonical_cmp(other),
                encoded[i].cmp(&encoded[j]),
                "{} vs {}",
                encoded[i],
                encoded[j],
            );
        }
    }
}

#[test]
fn in_memory_conversion_preserves_wire_shapes() {
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    enum Operand {
        Unit,
        Pair(u32, bool),
        Target { slot: u16 },
        Text(String),
    }

    let typed = BTreeMap::from([
        (-4, Some(Operand::Unit)),
        (0, Some(Operand::Pair(17, true))),
        (2, None),
        (4, Some(Operand::Target { slot: 3 })),
        (7, Some(Operand::Text("same text".into()))),
    ]);
    let semantic = to_value_serde(&typed).unwrap();
    assert_eq!(semantic.to_json(), serde_json::to_value(&typed).unwrap());
    assert_eq!(
        from_value_serde::<BTreeMap<_, _>>(&semantic).unwrap(),
        typed
    );
}

#[test]
fn editing_shared_records_preserves_the_original() {
    let original = node!({"kind":"Constant","args":{"amount":2}});
    let mut edited = original.clone();
    edited["args"]["amount"] = Value::from(9);
    assert_eq!(original["args"]["amount"], 2);
    assert_eq!(edited["args"]["amount"], 9);
}

#[test]
fn reordered_records_compare_each_nested_operand_once() {
    use std::cell::Cell;

    #[derive(Clone)]
    struct Probe<'a>(&'a Cell<usize>);

    impl PartialEq for Probe<'_> {
        fn eq(&self, _: &Self) -> bool {
            self.0.set(self.0.get() + 1);
            true
        }
    }

    let comparisons = Cell::new(0);
    let record = |keys: [&str; 3]| -> super::Map<String, Probe<'_>> {
        keys.into_iter()
            .map(|key| (key.into(), Probe(&comparisons)))
            .collect()
    };
    assert!(record(["args", "kind", "tag"]) == record(["args", "tag", "kind"]));
    assert_eq!(comparisons.get(), 3);
}

#[test]
fn tree_records_with_repeated_names_keep_one_field() {
    use oracle_ir::tree::Tree;
    let value = Value::object(vec![("a", node!(1)), ("b", node!(2)), ("a", node!(3))]);
    assert_eq!(serde_json::to_string(&value).unwrap(), r#"{"a":3,"b":2}"#);
    let many: Vec<_> = (0..40).map(|_| ("same", node!(true))).collect();
    assert_eq!(
        serde_json::to_string(&Value::object(many)).unwrap(),
        r#"{"same":true}"#
    );
}
