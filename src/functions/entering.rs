//! Source-entry replacement "you" uses the incoming prospective controller.
use crate::model::value::{Value, node};
use crate::pattern::{Bindings, Pattern};
use crate::semantic_values::{OwnedValues, SemanticValues, tagged};

fn controller<S: SemanticValues>(values: &mut S) -> Result<S::Item, S::Error> {
    let subject = tagged(values, "EventSubject", None)?;
    tagged(values, "ControllerOf", Some(subject))
}

fn walk<S: SemanticValues>(
    values: &mut S,
    value: &S::Item,
    inverse: bool,
) -> Result<Option<S::Item>, S::Error> {
    let kind = values.tag(value, "kind");
    if kind == Some("AbilityController") && !inverse {
        return controller(values).map(Some);
    }
    if inverse
        && kind == Some("ControllerOf")
        && let Some(subject) = values.field(value, "args")
        && values.tag(subject, "kind") == Some("EventSubject")
        && values
            .fields(subject)
            .is_some_and(|fields| fields.count() == 1)
    {
        return tagged(values, "AbilityController", None).map(Some);
    }
    let symbol = values.tag(value, "$sym");
    if !inverse && symbol == Some("subject") {
        let controller = controller(values)?;
        return tagged(values, "One", Some(controller)).map(Some);
    }
    // New ability holders/owning frames keep their own meaning of "you".
    // Scope markers for lexical programs do not themselves introduce a holder.
    if symbol == Some("holder")
        || crate::traverse::boundary_of(symbol, kind, false) == crate::traverse::Boundary::Ability
        || kind == Some("GrantAbility")
    {
        return Ok(None);
    }
    if matches!(kind, Some("CreateTrigger" | "CreateReplacement")) {
        let mut edited = None;
        for field in ["event", "duration"] {
            if let Some(header) = values.path(value, &["args", field]).cloned()
                && let Some(header) = walk(values, &header, inverse)?
            {
                let current = edited.as_ref().unwrap_or(value);
                edited = Some(values.replace_at(current, &["args", field], header)?);
            }
        }
        return Ok(edited);
    }
    values.children_edit(value, |values, child, _| walk(values, child, inverse))
}

fn transform<S: SemanticValues>(
    values: &mut S,
    value: &S::Item,
    inverse: bool,
) -> Result<S::Item, S::Error> {
    let Some(body) = values.path(value, &["args", "body"]).cloned().filter(|_| {
        values.tag(value, "kind") == Some("Replacement")
            && values
                .path(value, &["args", "active"])
                .and_then(|item| values.str(item))
                == Some("SourceEntering")
    }) else {
        return Err(S::refused(
            "@entering_controller needs a source-entry replacement",
        ));
    };
    super::value_bounds(values, value)?;
    if let Some(body) = walk(values, &body, inverse)? {
        values.replace_at(value, &["args", "body"], body)
    } else {
        Ok(value.clone())
    }
}

pub(crate) fn bind<S: SemanticValues>(
    values: &mut S,
    value: &S::Item,
) -> Result<S::Item, S::Error> {
    transform(values, value, false)
}

fn same_native_meaning(left: &Value, right: &Value) -> bool {
    let mut left = node!([left]);
    let mut right = node!([right]);
    crate::model::canonical::abilities(&mut left).is_ok()
        && crate::model::canonical::abilities(&mut right).is_ok()
        && left == right
}

pub(crate) fn unify<'p, 'v>(
    args: &'p [Pattern],
    value: &'v Value,
    bindings: Bindings<'p, 'v>,
) -> Vec<Bindings<'p, 'v>> {
    let [inner] = args else { return Vec::new() };
    let Ok(surface) = transform(&mut OwnedValues, value, true) else {
        return Vec::new();
    };
    // Native canonicalization reduces the incoming controller outside event
    // headers/closures. Check the whole owning frame through that same native
    // implementation, including unbinding markers, rather than a local alias.
    // Edited history/closure operands still cannot silently print as entry "you".
    // Match first: binding is the costly check, and most candidates fail to match.
    let keeps_meaning = |form: &Value| {
        bind(&mut OwnedValues, form).is_ok_and(|bound| same_native_meaning(&bound, value))
    };
    let mut out = inner.unify(value, bindings.clone());
    if !out.is_empty() && !keeps_meaning(value) {
        out.clear();
    }
    if surface != *value {
        let found = inner.unify_made(&surface, &bindings);
        if !found.is_empty() && keeps_meaning(&surface) {
            out.extend(found);
        }
    }
    out
}
