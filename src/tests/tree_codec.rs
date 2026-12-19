//! The generated tree codec reads and writes exactly what the Serde derives do
//! for every canonical form: same acceptance, same typed result, same JSON.
use crate::model::ir::{Ability, UnifiedCard};
use crate::model::tree::{FromTree, ToTree};
use crate::model::value::{Value, from_value, from_value_serde, node, to_value, to_value_serde};
use serde::{Serialize, de::DeserializeOwned};

fn text(value: &Value) -> String {
    serde_json::to_string(value).unwrap()
}

/// Read `value` both ways; both must refuse, or both must accept and write
/// the same JSON text through both writers.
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
            "{}: tree {:?}, serde {:?}\n{}",
            std::any::type_name::<T>(),
            tree.err(),
            serde.err(),
            text(value)
        ),
    }
}

/// Every distinct record in the fixtures, readings and their parts alike.
fn records() -> Vec<Value> {
    fn walk(value: &Value, seen: &mut std::collections::BTreeSet<String>, out: &mut Vec<Value>) {
        match value {
            Value::Object(fields) => {
                if seen.insert(text(value)) {
                    out.push(value.clone());
                }
                fields.values().for_each(|child| walk(child, seen, out));
            }
            Value::Array(items) => items.iter().for_each(|child| walk(child, seen, out)),
            _ => {}
        }
    }
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let mut paths: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    let (mut seen, mut out) = (Default::default(), Vec::new());
    for path in paths {
        let fixture: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        walk(&fixture, &mut seen, &mut out);
    }
    out
}

/// One mutation of the `target`th object or array met in pre-order.
fn mutate(value: &Value, target: usize, kind: usize, seen: &mut usize) -> Option<Value> {
    match value {
        Value::Object(fields) => {
            let here = *seen == target;
            *seen += 1;
            if here {
                let mut fields = fields.clone();
                let first = fields.iter().next().map(|(name, _)| name.clone());
                match kind {
                    0 => {
                        fields.remove(&first?);
                    }
                    1 => {
                        fields.insert("unknown".into(), Value::Null);
                    }
                    2 => return Some(Value::Null),
                    3 => return Some(node!("Bogus")),
                    4 if fields.get("kind").is_some() => {
                        fields.remove("args")?;
                    }
                    5 if fields.get("kind").is_some() => {
                        fields.insert("args".into(), Value::Null);
                    }
                    6 => {
                        let name = first?;
                        let inner = fields.get(&name)?.clone();
                        fields.insert(
                            name,
                            if inner.is_null() {
                                node!(1)
                            } else {
                                Value::Null
                            },
                        );
                    }
                    _ => return None,
                }
                return Some(Value::Object(fields));
            }
            for (name, child) in fields.iter() {
                if let Some(changed) = mutate(child, target, kind, seen) {
                    let mut fields = fields.clone();
                    fields.insert(name.clone(), changed);
                    return Some(Value::Object(fields));
                }
            }
            None
        }
        Value::Array(items) => {
            let here = *seen == target;
            *seen += 1;
            if here {
                return match kind {
                    0 => Some(Value::Array(Vec::new())),
                    2 => Some(Value::Null),
                    _ => None,
                };
            }
            for (index, child) in items.iter().enumerate() {
                if let Some(changed) = mutate(child, target, kind, seen) {
                    let mut items = items.clone();
                    items[index] = changed;
                    return Some(Value::Array(items));
                }
            }
            None
        }
        _ => None,
    }
}

#[test]
fn fixture_records_and_their_mutations_read_alike() {
    use crate::model::ir::{
        Change, Condition, Cost, EventSpec, Expr, Instruction, ObjectFilter, ObjectRef, ObjectSet,
        Operation, PlayerRef,
    };
    let records = records();
    let mut accepted = [0usize; 13];
    let mut mutations = 0;
    for record in &records {
        let found = [
            agree::<Ability>(record),
            agree::<UnifiedCard>(record),
            agree::<Instruction>(record),
            agree::<Operation>(record),
            agree::<Expr>(record),
            agree::<ObjectFilter>(record),
            agree::<ObjectSet>(record),
            agree::<ObjectRef>(record),
            agree::<PlayerRef>(record),
            agree::<Condition>(record),
            agree::<Cost>(record),
            agree::<EventSpec>(record),
            agree::<Change>(record),
        ];
        for (count, found) in accepted.iter_mut().zip(found) {
            *count += usize::from(found);
        }
        if !found[0] {
            continue;
        }
        // Bounded per ability: the first nodes for each kind of mutation.
        for target in 0..24 {
            for kind in 0..7 {
                if let Some(changed) = mutate(record, target, kind, &mut 0) {
                    agree::<Ability>(&changed);
                    mutations += 1;
                }
            }
        }
    }
    assert!(records.len() > 10_000, "{} records", records.len());
    // The fixtures hold one whole card; every other type reads many times.
    assert!(accepted[1] >= 1 && accepted.iter().filter(|&&count| count > 20).count() == 12);
    assert!(mutations > 20_000, "{mutations} mutations");
}
