//! Which values a `@sem` pattern that starts with a function could fit, judged
//! by the value's root alone. The print index files these patterns under the
//! root shapes they can take, so that it does not offer them for every value.
//!
//! A shape is a root `kind` tag, a set of field names when the root has no
//! tag, or that the value is a list or a scalar. A value that carries `$sym`
//! can fit any symbol through the structural fallback, so it has no shape and
//! is never ruled out. Each function listed in [`of_symbol`] mirrors its branch
//! of `Pattern::unify_symbol`; any other function may fit any value.
use super::{Pattern, constraints, reference_symbols, transparent_symbol};
use crate::model::value::Value;
use rustc_hash::FxHasher;
use std::hash::{Hash, Hasher};

/// What a value's root shows. Tags and field sets are kept as hashes: two
/// that share one only offer a pattern for a value it does not fit, which
/// unifying then refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Shape {
    Kind(u64),
    Fields(u64),
    List,
    Scalar,
}

pub(crate) fn kind(tag: &str) -> Shape {
    let mut state = FxHasher::default();
    tag.hash(&mut state);
    Shape::Kind(state.finish())
}

/// Field names in any order, since a pattern's fields need not be sorted.
fn fields<'a>(names: impl Iterator<Item = &'a str>) -> Shape {
    let (mut sum, mut count) = (0u64, 0u64);
    for name in names {
        let mut state = FxHasher::default();
        name.hash(&mut state);
        sum = sum.wrapping_add(state.finish());
        count += 1;
    }
    Shape::Fields(sum ^ count.rotate_left(56))
}

/// The value's root shape, or `None` when it carries `$sym`.
pub(crate) fn of_value(value: &Value) -> Option<Shape> {
    match value {
        Value::Object(object) => {
            if object.contains_key("$sym") {
                return None;
            }
            Some(match object.get("kind") {
                Some(Value::String(tag)) => kind(tag),
                _ => fields(object.iter().map(|(name, _)| name.as_str())),
            })
        }
        Value::Array(_) => Some(Shape::List),
        _ => Some(Shape::Scalar),
    }
}

/// Every root shape a value matching `pattern` could have, or `None` when it
/// could have any.
pub(crate) fn of_pattern(pattern: &Pattern) -> Option<Vec<Shape>> {
    match pattern {
        Pattern::Value(value) => of_value(value).map(|shape| vec![shape]),
        Pattern::Hole(..) => None,
        // An object pattern needs exactly its own fields.
        Pattern::Object(entries) => match entries.iter().find(|(name, _)| name == "kind") {
            Some((_, Pattern::Value(Value::String(tag)))) => Some(vec![kind(tag)]),
            Some((_, Pattern::Value(_))) | None => {
                Some(vec![fields(entries.iter().map(|(name, _)| name.as_str()))])
            }
            Some(_) => None,
        },
        Pattern::List(_) => Some(vec![Shape::List]),
        Pattern::Symbol(name, args) => of_symbol(name, args),
    }
}

fn union(mut shapes: Vec<Shape>, more: Option<Vec<Shape>>) -> Option<Vec<Shape>> {
    shapes.extend(more?);
    shapes.sort_unstable();
    shapes.dedup();
    Some(shapes)
}

/// Mirrors the order in which `Pattern::unify_with` and `unify_symbol` try a
/// symbol: whatever could claim the name first decides what it can fit.
fn of_symbol(name: &str, args: &[Pattern]) -> Option<Vec<Shape>> {
    if name == crate::functions::shared_statics::SUBJECT_SLOT {
        return Some(vec![kind("One")]);
    }
    if crate::functions::shared_statics::SharedStatic::named(name).is_some()
        || super::moves_source(name)
    {
        return None;
    }
    let name = crate::bind::damage_relative::ordinary_name(name);
    if reference_symbols::is_context(name) || constraints::unconstrained(name) {
        return None;
    }
    match (name, args) {
        // Only a source-entry replacement has an incoming controller.
        ("entering_controller", _) => Some(vec![kind("Replacement")]),
        // Presented, or bare and matching the ability itself.
        (
            "optional_ability_label" | "optional_ability_reminder" | "optional_cost_reminder",
            [ability, _],
        ) => union(vec![kind("WithPresentation")], of_pattern(ability)),
        ("unlabelled_instructions", _) => Some(vec![Shape::List]),
        // The ability itself, or the last of a list of them.
        ("chapter_reminder", [ability, _]) => of_pattern(ability),
        _ if crate::functions::contextual_reminder::is_symbol(name) => {
            Some(vec![kind("WithPresentation"), Shape::List])
        }
        // The body is matched against the value with only inner operands
        // abstracted, so the root keeps its tag and fields.
        ("where" | "where_snapshot", [body, _]) => of_pattern(body),
        ("apply", [_, body]) => union(vec![Shape::List], of_pattern(body)),
        // A conjunction, nothing, or one conjunct that an argument takes whole.
        ("and", _) => args.iter().try_fold(
            vec![kind("AllOf"), kind("Any"), Shape::Scalar],
            |shapes, argument| union(shapes, of_pattern(argument)),
        ),
        _ if transparent_symbol(name)
            && !matches!(name, "remember_object" | "remember_operand") =>
        {
            args.first().map_or(Some(Vec::new()), of_pattern)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ir_schema::Ty;
    use crate::model::value::node;
    use crate::pattern::Bindings;

    fn fits(pattern: &Pattern, value: &Value) -> bool {
        !pattern.unify(value, Bindings::new()).is_empty()
    }

    fn allows(pattern: &Pattern, value: &Value) -> bool {
        match (of_pattern(pattern), of_value(value)) {
            (Some(shapes), Some(shape)) => shapes.contains(&shape),
            _ => true,
        }
    }

    #[test]
    fn a_symbol_is_offered_only_the_shapes_it_can_fit() {
        let draw = Pattern::Value(node!({"kind":"Draw","args":1}));
        let scope = Pattern::Symbol("scope".into(), vec![draw.clone()]);
        let label = Pattern::Symbol(
            "optional_ability_label".into(),
            vec![draw.clone(), Pattern::Hole("label".into(), Ty::Opaque)],
        );
        let values = [
            node!({"kind":"Draw","args":1}),
            node!({"kind":"Discard","args":1}),
            node!({"kind":"WithPresentation","args":{"ability":{"kind":"Draw","args":1},"label":"x","reminder":false}}),
            node!({"$sym":"scope","args":[{"kind":"Draw","args":1}],"at":0}),
            node!([1]),
            node!(3),
        ];
        for pattern in [&scope, &label] {
            for value in &values {
                assert!(
                    !fits(pattern, value) || allows(pattern, value),
                    "{pattern:?} {value:?}"
                );
            }
        }
        assert!(!allows(&scope, &values[1]));
        assert!(!allows(&label, &values[1]));
        assert!(allows(&label, &values[2]));
        assert!(allows(&scope, &values[3]));
    }

    #[test]
    fn a_name_claimed_earlier_has_no_shapes() {
        let hole = || Pattern::Hole("x".into(), Ty::Opaque);
        for name in [
            "it",
            "card_name",
            "next",
            "zone_members",
            "defining_static",
            "shared_static_subject",
        ] {
            assert_eq!(of_symbol(name, &[hole(), hole()]), None, "{name}");
        }
        let field_order = |names: [&str; 2]| fields(names.into_iter());
        assert_eq!(field_order(["a", "b"]), field_order(["b", "a"]));
    }
}
