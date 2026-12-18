//! A newly written damage source cannot also be the permanent it damages.
//!
//! "Target creature you control deals damage ... to that permanent" introduces
//! its source in the same clause. A qualified recipient that would otherwise
//! name that new source names the earlier object instead; "itself" spells a
//! source damaging itself.
use super::{Scope, Step, qualified, references, symbol_name};
use crate::model::ir::{ObjectKind, ObjectRef};
use crate::model::value::Value;

pub(super) fn recipient(
    root: &Value,
    path: &[Step],
    introduced: &[references::TargetIntroduction],
    scope: &Scope,
    contexts: &references::Contexts,
    resolved: Value,
) -> Result<Value, String> {
    if path.len() > 128 {
        return Err("damage counterpart reference depth exceeds 128".into());
    }
    let Some(position) = path
        .iter()
        .rposition(|step| matches!(step, Step::Key(key) if key == "recipients"))
    else {
        return Ok(resolved);
    };
    let Some((Step::Key(args), operation_path)) = path[..position].split_last() else {
        return Ok(resolved);
    };
    let Some(operation) = at(root, operation_path) else {
        return Ok(resolved);
    };
    if args != "args" || operation["kind"] != "DealDamage" {
        return Ok(resolved);
    }
    // Only the recipient set and its reference annotations lie between them.
    let mut node = &operation["args"]["recipients"];
    if node["kind"] != "Objects" {
        return Ok(resolved);
    }
    for step in &path[position + 1..] {
        let wrapper = node.is_array()
            || matches!(node["kind"].as_str(), Some("Objects" | "One"))
            || matches!(
                symbol_name(node),
                Some("qualified_members" | "remember_operand")
            );
        let next = match step {
            Step::Key(key) => node.get(key),
            Step::Index(index) => node.get(*index),
        };
        let Some(next) = next.filter(|_| wrapper) else {
            return Ok(resolved);
        };
        node = next;
    }
    if symbol_name(node) != Some("qualified_object") || node["args"][0] != "Permanent" {
        return Ok(resolved);
    }
    let mut source =
        references::bound_reference(&operation["args"]["source"], introduced, scope.target_base)?;
    super::filters::strip(&mut source);
    if source != resolved {
        return Ok(resolved);
    }
    let Ok(ObjectRef::Target { slot, index: 0 }) = crate::model::value::from_value(&source) else {
        return Ok(resolved);
    };
    let mut source_path = operation_path.to_vec();
    source_path.extend(["args", "source"].map(|key| Step::Key(key.into())));
    let Some(prior) = contexts.target_actor(&source_path, usize::from(slot.0)) else {
        return Ok(resolved);
    };
    let Ok(earlier) = qualified::resolve(node, prior, false, qualified::NounUse::Ordinary) else {
        return Ok(resolved);
    };
    // One earlier permanent must be known; a fallback alone changes nothing.
    if earlier == source
        || !qualified::known_scalar(prior, &earlier, &ObjectKind::Permanent, &node["args"][1])
    {
        return Ok(resolved);
    }
    Ok(earlier)
}

fn at<'a>(mut value: &'a Value, path: &[Step]) -> Option<&'a Value> {
    for step in path {
        value = match step {
            Step::Key(key) => value.get(key)?,
            Step::Index(index) => value.get(*index)?,
        };
    }
    Some(value)
}
