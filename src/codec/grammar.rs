//! Values, patterns and productions in compiled grammar tables.
use super::{Decode, Encode, Reader, Result, Writer};
use crate::grammar::{Alternative, Class, Rule, Sym};
use crate::model::ir_schema::Ty;
use crate::model::value::{Map, Number, Value};
use crate::pattern::{Item, Pattern};

impl Encode for Value {
    fn encode(&self, out: &mut Writer) {
        match self {
            Value::Null => out.u8(0),
            Value::Bool(false) => out.u8(1),
            Value::Bool(true) => out.u8(2),
            Value::Number(number) => number.encode(out),
            Value::String(text) => {
                out.u8(6);
                out.str(text);
            }
            Value::Array(items) => {
                out.u8(7);
                items.encode(out);
            }
            Value::Object(fields) => {
                out.u8(8);
                out.len(fields.len());
                for (name, field) in fields.iter() {
                    out.str(name);
                    field.encode(out);
                }
            }
        }
    }
}

impl Encode for Number {
    fn encode(&self, out: &mut Writer) {
        if let Some(value) = self.as_u64() {
            out.u8(3);
            out.u64(value);
        } else if self.is_f64() {
            out.u8(5);
            out.u64(self.as_f64().unwrap_or_default().to_bits());
        } else {
            out.u8(4);
            // Only negative integers are held as signed.
            out.u64(self.as_i64().unwrap_or_default().unsigned_abs());
        }
    }
}

impl Decode for Value {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        input.nested(|input| {
            Ok(match input.u8()? {
                0 => Value::Null,
                1 => Value::Bool(false),
                2 => Value::Bool(true),
                3 => Value::from(input.u64()?),
                4 => {
                    let magnitude = input.u64()?;
                    let value = 0i64
                        .checked_sub_unsigned(magnitude)
                        .filter(|value| *value < 0)
                        .ok_or("compiled grammar has an invalid number")?;
                    Value::from(value)
                }
                5 => Number::from_f64(f64::from_bits(input.u64()?))
                    .map(Value::Number)
                    .ok_or("compiled grammar has an invalid number")?,
                6 => Value::String(input.str()?.to_string()),
                7 => Value::Array(Vec::decode(input)?),
                8 => {
                    let len = input.len(2)?;
                    let mut fields = Map::with_capacity(len);
                    for _ in 0..len {
                        let name = input.str()?.to_string();
                        let field = Value::decode(input)?;
                        if fields.insert(name, field).is_some() {
                            return Err("compiled grammar repeats a field".into());
                        }
                    }
                    Value::Object(fields)
                }
                _ => return Err("compiled grammar has an invalid value".into()),
            })
        })
    }
}

impl Encode for Ty {
    fn encode(&self, out: &mut Writer) {
        match self {
            Ty::Named(name) => {
                out.u8(0);
                out.str(name);
            }
            Ty::Vec(inner) => {
                out.u8(1);
                inner.encode(out);
            }
            Ty::Option(inner) => {
                out.u8(2);
                inner.encode(out);
            }
            Ty::Tuple(items) => {
                out.u8(3);
                items.encode(out);
            }
            Ty::Opaque => out.u8(4),
        }
    }
}

impl Decode for Ty {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        input.nested(|input| {
            Ok(match input.u8()? {
                0 => Ty::Named(input.str()?.to_string()),
                1 => Ty::Vec(Box::new(Ty::decode(input)?)),
                2 => Ty::Option(Box::new(Ty::decode(input)?)),
                3 => Ty::Tuple(Vec::decode(input)?),
                4 => Ty::Opaque,
                _ => return Err("compiled grammar has an invalid type".into()),
            })
        })
    }
}

impl Encode for Pattern {
    fn encode(&self, out: &mut Writer) {
        match self {
            Pattern::Value(value) => {
                out.u8(0);
                value.encode(out);
            }
            Pattern::Hole(name, ty) => {
                out.u8(1);
                out.str(name);
                ty.encode(out);
            }
            Pattern::Object(fields) => {
                out.u8(2);
                fields.encode(out);
            }
            Pattern::List(items) => {
                out.u8(3);
                items.encode(out);
            }
            Pattern::Symbol(name, args) => {
                out.u8(4);
                out.str(name);
                args.encode(out);
            }
        }
    }
}

impl Decode for Pattern {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        input.nested(|input| {
            Ok(match input.u8()? {
                0 => Pattern::Value(Value::decode(input)?),
                1 => Pattern::Hole(input.str()?.to_string(), Ty::decode(input)?),
                2 => Pattern::Object(Vec::decode(input)?),
                3 => Pattern::List(Vec::decode(input)?),
                4 => Pattern::Symbol(input.str()?.to_string(), Vec::decode(input)?),
                _ => return Err("compiled grammar has an invalid pattern".into()),
            })
        })
    }
}

impl Encode for Item {
    fn encode(&self, out: &mut Writer) {
        match self {
            Item::One(pattern) => {
                out.u8(0);
                pattern.encode(out);
            }
            Item::Splice(name, ty) => {
                out.u8(1);
                out.str(name);
                ty.encode(out);
            }
        }
    }
}

impl Decode for Item {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        Ok(match input.u8()? {
            0 => Item::One(Pattern::decode(input)?),
            1 => Item::Splice(input.str()?.to_string(), Ty::decode(input)?),
            _ => return Err("compiled grammar has an invalid list item".into()),
        })
    }
}

const CLASSES: [Class; 7] = [
    Class::Number,
    Class::Word,
    Class::Capitalized,
    Class::SelfName,
    Class::Newline,
    Class::SelfFullName,
    Class::MeldName,
];

impl Encode for Class {
    fn encode(&self, out: &mut Writer) {
        let index = CLASSES.iter().position(|class| class == self);
        out.u8(index.map_or(u8::MAX, |index| index as u8));
    }
}

impl Decode for Class {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        CLASSES
            .get(input.u8()? as usize)
            .copied()
            .ok_or_else(|| "compiled grammar has an invalid class".into())
    }
}

impl Encode for Sym {
    fn encode(&self, out: &mut Writer) {
        match self {
            Sym::Word(word) => {
                out.u8(0);
                out.str(word);
            }
            Sym::Mark(mark) => {
                out.u8(1);
                mark.encode(out);
            }
            Sym::Class(class) => {
                out.u8(2);
                class.encode(out);
            }
            Sym::Rule(rule) => {
                out.u8(3);
                out.u32(*rule);
            }
        }
    }
}

impl Decode for Sym {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        Ok(match input.u8()? {
            0 => Sym::Word(input.str()?.to_string()),
            1 => Sym::Mark(char::decode(input)?),
            2 => Sym::Class(Class::decode(input)?),
            3 => Sym::Rule(input.rule()?),
            _ => return Err("compiled grammar has an invalid symbol".into()),
        })
    }
}

impl Encode for Alternative {
    fn encode(&self, out: &mut Writer) {
        let Self { syms, holes } = self;
        syms.encode(out);
        holes.encode(out);
    }
}

impl Decode for Alternative {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            syms: Vec::decode(input)?,
            holes: Vec::decode(input)?,
        })
    }
}

impl Encode for Rule {
    fn encode(&self, out: &mut Writer) {
        let Self {
            name,
            alternatives,
            sem,
            ty,
            prefer,
        } = self;
        out.str(name);
        alternatives.encode(out);
        sem.encode(out);
        ty.encode(out);
        prefer.encode(out);
    }
}

impl Decode for Rule {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            name: input.str()?.to_string(),
            alternatives: Vec::decode(input)?,
            sem: Option::decode(input)?,
            ty: Option::decode(input)?,
            prefer: Vec::decode(input)?,
        })
    }
}

/// The rule count first, so every reference in them is checked.
pub(crate) fn encode_rules(rules: &[Rule], out: &mut Writer) {
    rules.encode(out);
}

pub(crate) fn decode_rules(input: &mut Reader<'_>) -> Result<Vec<Rule>> {
    let len = input.len(1)?;
    input.rules = len;
    let mut rules = Vec::with_capacity(len);
    for _ in 0..len {
        rules.push(Rule::decode(input)?);
    }
    Ok(rules)
}
