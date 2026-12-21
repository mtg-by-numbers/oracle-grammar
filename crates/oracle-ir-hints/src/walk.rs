//! One schema-directed walk of a semantic value, in declaration order.
//!
//! The walk reads the same table the contract's ID-site and presentation
//! passes read (`Schema::of_ir`), so a type or field added to the IR is
//! visited without a change here. A field name is never taken for a variant:
//! every step is chosen by the declared type, not by the spelling of a key.
use crate::HintError;
use oracle_ir_contract::ir_schema::{Fields, Schema, Ty, TypeDef};
use oracle_ir_contract::value::Value;

/// The deepest declared nesting a walk accepts, as the contract's own walks do.
pub(crate) const MAX_DEPTH: u32 = 256;
/// The most nodes one walk visits.
pub(crate) const MAX_NODES: u32 = 1_000_000;

/// What a walk reports. `owner` is `Type` for a record and `Type::Variant`
/// for an enum variant, as the contract's binding roles name a position.
pub(crate) trait Shape {
    /// An enum node, and where it sits. Return false to leave its operands
    /// unvisited.
    fn enter(&mut self, at: Site, ty: &str, variant: &str) -> bool;
    fn leave(&mut self, at: Site, ty: &str, variant: &str);
    /// A node of a type the table does not hold: a scalar, a string, or a
    /// vocabulary word.
    fn leaf(&mut self, at: Site, ty: &str, value: &Value);
}

pub(crate) fn schema() -> Result<&'static Schema, HintError> {
    oracle_ir_contract::canonical::schema().map_err(HintError::Schema)
}

pub(crate) struct Walker<'s, S> {
    schema: &'s Schema,
    pub(crate) shape: S,
    nodes: u32,
    /// The deepest declared node reached.
    pub(crate) depth: u32,
}

/// Where a node sits: its owner, and its field name when it has one. A
/// positional operand and an item of a list have their owner's site.
#[derive(Clone, Copy)]
pub(crate) struct Site<'a> {
    pub(crate) owner: &'a str,
    pub(crate) field: Option<&'a str>,
}

impl<'s, S: Shape> Walker<'s, S> {
    pub(crate) fn new(schema: &'s Schema, shape: S) -> Self {
        Self {
            schema,
            shape,
            nodes: 0,
            depth: 0,
        }
    }

    /// Walk `value` as the named declared type.
    pub(crate) fn named(&mut self, ty: &str, value: &Value) -> Result<(), HintError> {
        let site = Site {
            owner: "",
            field: None,
        };
        self.node(&Ty::Named(ty.to_string()), value, site, 0)
    }

    fn node(&mut self, ty: &Ty, value: &Value, site: Site, depth: u32) -> Result<(), HintError> {
        self.nodes += 1;
        if depth > MAX_DEPTH {
            return Err(HintError::Limit("depth"));
        }
        if self.nodes > MAX_NODES {
            return Err(HintError::Limit("nodes"));
        }
        match ty {
            Ty::Opaque => Ok(()),
            Ty::Option(_) if value.is_null() => Ok(()),
            Ty::Option(inner) => self.node(inner, value, site, depth),
            Ty::Vec(inner) => {
                let items = value.as_array().ok_or_else(|| shape(site.owner, "list"))?;
                items
                    .iter()
                    .try_for_each(|item| self.node(inner, item, site, depth + 1))
            }
            Ty::Tuple(parts) => self.tuple(parts, value, site, depth),
            Ty::Named(name) => self.declared(name, value, site, depth),
        }
    }

    fn tuple(
        &mut self,
        parts: &[Ty],
        value: &Value,
        site: Site,
        depth: u32,
    ) -> Result<(), HintError> {
        let items = value
            .as_array()
            .filter(|items| items.len() == parts.len())
            .ok_or_else(|| shape(site.owner, "tuple"))?;
        let positional = Site {
            owner: site.owner,
            field: None,
        };
        parts
            .iter()
            .zip(items)
            .try_for_each(|(ty, item)| self.node(ty, item, positional, depth + 1))
    }

    fn declared(
        &mut self,
        name: &str,
        value: &Value,
        site: Site,
        depth: u32,
    ) -> Result<(), HintError> {
        self.depth = self.depth.max(depth);
        match self.schema.types.get(name) {
            None => {
                self.shape.leaf(site, name, value);
                Ok(())
            }
            Some(TypeDef::Struct(fields)) => self.fields(name, fields, Some(value), depth + 1),
            Some(TypeDef::Enum { adjacent, variants }) => {
                let (variant, operands) = if *adjacent {
                    let kind = value.get("kind").and_then(Value::as_str);
                    (kind, value.get("args"))
                } else if let Some(unit) = value.as_str() {
                    (Some(unit), None)
                } else {
                    let only = value
                        .as_object()
                        .filter(|fields| fields.len() == 1)
                        .and_then(|fields| fields.iter().next());
                    (
                        only.map(|(key, _)| key.as_str()),
                        only.map(|(_, value)| value),
                    )
                };
                let variant = variant.ok_or_else(|| shape(name, "variant name"))?;
                let Some((_, fields)) = variants.iter().find(|(known, _)| known == variant) else {
                    return Err(shape(name, "known variant"));
                };
                if self.shape.enter(site, name, variant) {
                    let owner = format!("{name}::{variant}");
                    self.fields(&owner, fields, operands, depth + 1)?;
                }
                self.shape.leave(site, name, variant);
                Ok(())
            }
        }
    }

    fn fields(
        &mut self,
        owner: &str,
        fields: &Fields,
        value: Option<&Value>,
        depth: u32,
    ) -> Result<(), HintError> {
        let absent = Value::Null;
        match fields {
            Fields::Unit => Ok(()),
            Fields::Tuple(parts) => {
                let value = value.ok_or_else(|| shape(owner, "operand"))?;
                let site = Site { owner, field: None };
                match parts.as_slice() {
                    [one] => self.node(one, value, site, depth),
                    parts => self.tuple(parts, value, site, depth),
                }
            }
            Fields::Named(parts) => {
                let value = value.ok_or_else(|| shape(owner, "record"))?;
                if !value.is_object() {
                    return Err(shape(owner, "record"));
                }
                parts.iter().try_for_each(|(field, ty)| {
                    let site = Site {
                        owner,
                        field: Some(field),
                    };
                    // An absent field reads as an absent option, as the tree
                    // conversion reads it; a declared list or enum refuses it.
                    self.node(
                        ty,
                        value.get(field.as_str()).unwrap_or(&absent),
                        site,
                        depth,
                    )
                })
            }
        }
    }
}

fn shape(ty: &str, problem: &'static str) -> HintError {
    HintError::Shape {
        ty: ty.to_string(),
        problem,
    }
}
