use crate::model::ir_schema::{Fields, Schema, Ty, TypeDef};
use crate::model::value::Value;
use serde::{Deserialize, Serialize};

/// An address in typed IR, independent of the Serde enum representation.
/// A one-field tuple variant uses `Variant` followed by `Index(0)`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AstPath(pub Vec<PathStep>);

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathStep {
    Variant(String),
    Field(String),
    Index(usize),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum WireStep {
    Field(String),
    Index(usize),
}

#[derive(Clone, Copy)]
pub(crate) enum WireRef<'a> {
    Field(&'a str),
    Index(usize),
}

impl From<WireRef<'_>> for WireStep {
    fn from(step: WireRef<'_>) -> Self {
        match step {
            WireRef::Field(field) => Self::Field(field.to_owned()),
            WireRef::Index(index) => Self::Index(index),
        }
    }
}

pub(crate) fn schema() -> &'static Schema {
    crate::model::canonical::schema().expect("the owned AST declarations have a valid schema")
}

impl AstPath {
    /// Rebase a face-relative path at a selected ability or mode.
    pub fn relative_to(&self, root: &Self) -> Option<Self> {
        Some(Self(self.0.strip_prefix(root.0.as_slice())?.to_vec()))
    }
}

/// Walk the typed structure while retaining the wire address of each node.
/// In an unbound surface an unresolved operand may stop a branch, but must
/// not make an unrelated field (or Serde's `kind` tag) a typed operand.
pub(crate) fn walk<'a>(
    ty: &Ty,
    value: &'a Value,
    mut visit: impl FnMut(&str, &'a Value, &AstPath, &[WireStep]),
) {
    Cursor {
        ast: AstPath::default(),
        wire: Vec::new(),
        visit: &mut visit,
    }
    .walk(ty, value);
}

struct Cursor<'v, F> {
    ast: AstPath,
    wire: Vec<WireStep>,
    visit: &'v mut F,
}

impl<'a, F: FnMut(&str, &'a Value, &AstPath, &[WireStep])> Cursor<'_, F> {
    fn walk(&mut self, ty: &Ty, value: &'a Value) {
        if self.wire.len() >= 512 {
            return;
        }
        if let Some(inner) = wrapped_operand(value) {
            self.wire.push(WireStep::Field("args".into()));
            self.wire.push(WireStep::Index(0));
            self.walk(ty, inner);
            self.wire.pop();
            self.wire.pop();
            return;
        }
        match ty {
            Ty::Named(name) => {
                (self.visit)(name, value, &self.ast, &self.wire);
                match schema().types.get(name) {
                    Some(TypeDef::Struct(fields)) => self.fields(fields, value),
                    Some(TypeDef::Enum { adjacent, variants }) => {
                        self.variant(name, *adjacent, variants, value);
                    }
                    None => {}
                }
            }
            Ty::Vec(item) => {
                if let Some(items) = value.as_array() {
                    for (index, value) in items.iter().enumerate() {
                        self.index(index, item, value, true);
                    }
                }
            }
            Ty::Option(item) => {
                if !value.is_null() {
                    self.walk(item, value);
                }
            }
            Ty::Tuple(types) => self.tuple(types, value, false),
            Ty::Opaque => {}
        }
    }

    fn variant(
        &mut self,
        ty: &str,
        adjacent: bool,
        variants: &[(String, Fields)],
        value: &'a Value,
    ) {
        let tag = if adjacent {
            value.get("kind").and_then(Value::as_str)
        } else {
            value.as_str().or_else(|| {
                let object = value.as_object()?;
                (object.len() == 1).then(|| object.iter().next().map(|(key, _)| key.as_str()))?
            })
        };
        let Some(tag) = tag else {
            return;
        };
        let Some((tag, fields)) = variants.iter().find(|(name, _)| name == tag) else {
            return;
        };
        let payload = if adjacent { "args" } else { tag };
        if let Some(value) = value.get(payload) {
            self.ast.0.push(PathStep::Variant(tag.clone()));
            self.wire.push(WireStep::Field(payload.to_owned()));
            self.fields(fields, value);
            if ty == "Operand" && tag == "Vocabulary" {
                self.vocabulary_form(value);
            }
            self.wire.pop();
            self.ast.0.pop();
        }
    }

    /// A fieldless Operand::Vocabulary has a string form but also an
    /// explicit validated vocabulary family. Attribute that typed field,
    /// not other strings that happen to spell a subtype.
    fn vocabulary_form(&mut self, value: &'a Value) {
        let family = match value["family"].as_str() {
            Some("Color" | "SimpleColor") => "ManaColor",
            Some(family @ ("CreatureType" | "LandType" | "ManaColor")) => family,
            _ => return,
        };
        let Some(form) = value.get("form") else {
            return;
        };
        self.ast.0.push(PathStep::Field("form".into()));
        self.wire.push(WireStep::Field("form".into()));
        (self.visit)(family, form, &self.ast, &self.wire);
        self.wire.pop();
        self.ast.0.pop();
    }

    fn fields(&mut self, fields: &Fields, value: &'a Value) {
        match fields {
            Fields::Named(fields) => {
                for (key, ty) in fields {
                    if let Some(child) = value.get(key) {
                        self.ast.0.push(PathStep::Field(key.clone()));
                        self.wire.push(WireStep::Field(key.clone()));
                        self.walk(ty, child);
                        self.wire.pop();
                        self.ast.0.pop();
                    }
                }
            }
            Fields::Tuple(types) => self.tuple(types, value, true),
            Fields::Unit => {}
        }
    }

    fn tuple(&mut self, types: &[Ty], value: &'a Value, single_unwrapped: bool) {
        if single_unwrapped && let [ty] = types {
            self.index(0, ty, value, false);
        } else if let Some(items) = value.as_array() {
            for (index, (ty, item)) in types.iter().zip(items).enumerate() {
                self.index(index, ty, item, true);
            }
        }
    }

    fn index(&mut self, index: usize, ty: &Ty, value: &'a Value, serialized: bool) {
        self.ast.0.push(PathStep::Index(index));
        if serialized {
            self.wire.push(WireStep::Index(index));
        }
        self.walk(ty, value);
        if serialized {
            self.wire.pop();
        }
        self.ast.0.pop();
    }
}

/// An unbound operand whose payload is the same typed slot after binding.
/// These markers can affect scope or receipts, but introduce no AST field.
pub(crate) fn wrapped_operand(value: &Value) -> Option<&Value> {
    let symbol = value.get("$sym")?.as_str()?;
    if !matches!(
        symbol,
        "holder"
            | "scope"
            | "created_result"
            | "resolution"
            | "leading_if"
            | "other_filter"
            | "distributive_pump_subject"
            | "in_filter"
            | "member_count_it"
            | "implicit_control_change"
            | "independent_sentence"
            | "exile_followup"
            | "return_grant_set"
            | "owner_return"
            | "fight_prior_counterpart"
            | "reflexive"
            | "sacrificed_result"
            | "selected_result"
            | "drafted_result"
            | "search_move_result"
    ) {
        return None;
    }
    value.get("args")?.get(0)
}
