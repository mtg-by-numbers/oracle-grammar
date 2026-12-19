//! In-memory semantic values for grammar construction and contextual IR passes.
use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Index, IndexMut};

mod convert;
mod decode;
mod encode;
mod map;
mod number;
mod order;
mod syntax;
mod tree;
pub use crate::semantic_value as node;
pub use convert::{
    Error, LowerOperand, Operand, from_value, from_value_serde, to_value, to_value_serde,
};
pub use map::Map;
pub use number::Number;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Self>),
    Object(Map<String, Self>),
}

impl Value {
    pub fn as_object(&self) -> Option<&Map<String, Self>> {
        if let Self::Object(value) = self {
            Some(value)
        } else {
            None
        }
    }

    pub fn as_object_mut(&mut self) -> Option<&mut Map<String, Self>> {
        if let Self::Object(value) = self {
            Some(value)
        } else {
            None
        }
    }

    pub fn as_array(&self) -> Option<&Vec<Self>> {
        if let Self::Array(value) = self {
            Some(value)
        } else {
            None
        }
    }

    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Self>> {
        if let Self::Array(value) = self {
            Some(value)
        } else {
            None
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        if let Self::String(value) = self {
            Some(value)
        } else {
            None
        }
    }

    pub fn as_number(&self) -> Option<&Number> {
        if let Self::Number(value) = self {
            Some(value)
        } else {
            None
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        if let Self::Bool(value) = self {
            Some(*value)
        } else {
            None
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        self.as_number()?.as_i64()
    }
    pub fn as_u64(&self) -> Option<u64> {
        self.as_number()?.as_u64()
    }
    pub fn as_f64(&self) -> Option<f64> {
        self.as_number()?.as_f64()
    }
    pub fn is_i64(&self) -> bool {
        self.as_i64().is_some()
    }
    pub fn is_u64(&self) -> bool {
        self.as_u64().is_some()
    }
    pub fn is_f64(&self) -> bool {
        self.as_number().is_some_and(Number::is_f64)
    }
    pub fn is_number(&self) -> bool {
        matches!(self, Self::Number(_))
    }
    pub fn is_boolean(&self) -> bool {
        matches!(self, Self::Bool(_))
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }
    pub fn is_string(&self) -> bool {
        matches!(self, Self::String(_))
    }
    pub fn is_object(&self) -> bool {
        matches!(self, Self::Object(_))
    }
    pub fn is_array(&self) -> bool {
        matches!(self, Self::Array(_))
    }
    pub fn take(&mut self) -> Self {
        std::mem::take(self)
    }

    pub fn pointer(&self, path: &str) -> Option<&Self> {
        if path.is_empty() {
            return Some(self);
        }
        let mut value = self;
        for key in path.strip_prefix('/')?.split('/') {
            let key = decode_key(key);
            value = match value {
                Self::Array(items) => items.get(path_index(&key)?)?,
                Self::Object(fields) => fields.get(&key)?,
                _ => return None,
            };
        }
        Some(value)
    }

    pub fn pointer_mut(&mut self, path: &str) -> Option<&mut Self> {
        if path.is_empty() {
            return Some(self);
        }
        let mut value = self;
        for key in path.strip_prefix('/')?.split('/') {
            let key = decode_key(key);
            value = match value {
                Self::Array(items) => items.get_mut(path_index(&key)?)?,
                Self::Object(fields) => fields.get_mut(&key)?,
                _ => return None,
            };
        }
        Some(value)
    }

    pub fn get(&self, index: impl Field) -> Option<&Self> {
        index.get(self)
    }
    pub fn get_mut(&mut self, index: impl Field) -> Option<&mut Self> {
        index.get_mut(self)
    }
}

fn decode_key(key: &str) -> std::borrow::Cow<'_, str> {
    if key.contains('~') {
        key.replace("~1", "/").replace("~0", "~").into()
    } else {
        key.into()
    }
}

fn path_index(key: &str) -> Option<usize> {
    if key.starts_with('+') || key.starts_with('0') && key.len() > 1 {
        return None;
    }
    key.parse().ok()
}

pub trait Field {
    fn get(self, value: &Value) -> Option<&Value>;
    fn get_mut(self, value: &mut Value) -> Option<&mut Value>;
    fn insert(self, value: &mut Value) -> &mut Value;
}

impl Field for &str {
    fn get(self, value: &Value) -> Option<&Value> {
        value.as_object()?.get(self)
    }
    fn get_mut(self, value: &mut Value) -> Option<&mut Value> {
        value.as_object_mut()?.get_mut(self)
    }
    fn insert(self, value: &mut Value) -> &mut Value {
        if value.is_null() {
            *value = Value::Object(Map::new());
        }
        value
            .as_object_mut()
            .expect("field access requires a record")
            .entry(self)
            .or_default()
    }
}

impl Field for usize {
    fn get(self, value: &Value) -> Option<&Value> {
        value.as_array()?.get(self)
    }
    fn get_mut(self, value: &mut Value) -> Option<&mut Value> {
        value.as_array_mut()?.get_mut(self)
    }
    fn insert(self, value: &mut Value) -> &mut Value {
        self.get_mut(value).expect("list index out of bounds")
    }
}

impl Field for &usize {
    fn get(self, value: &Value) -> Option<&Value> {
        Field::get(*self, value)
    }
    fn get_mut(self, value: &mut Value) -> Option<&mut Value> {
        Field::get_mut(*self, value)
    }
    fn insert(self, value: &mut Value) -> &mut Value {
        Field::insert(*self, value)
    }
}

impl Field for &String {
    fn get(self, value: &Value) -> Option<&Value> {
        Field::get(self.as_str(), value)
    }
    fn get_mut(self, value: &mut Value) -> Option<&mut Value> {
        self.as_str().get_mut(value)
    }
    fn insert(self, value: &mut Value) -> &mut Value {
        self.as_str().insert(value)
    }
}

impl Field for String {
    fn get(self, value: &Value) -> Option<&Value> {
        Field::get(self.as_str(), value)
    }
    fn get_mut(self, value: &mut Value) -> Option<&mut Value> {
        self.as_str().get_mut(value)
    }
    fn insert(self, value: &mut Value) -> &mut Value {
        self.as_str().insert(value)
    }
}

impl Field for &&str {
    fn get(self, value: &Value) -> Option<&Value> {
        Field::get(*self, value)
    }
    fn get_mut(self, value: &mut Value) -> Option<&mut Value> {
        Field::get_mut(*self, value)
    }
    fn insert(self, value: &mut Value) -> &mut Value {
        Field::insert(*self, value)
    }
}

impl FromIterator<Value> for Value {
    fn from_iter<I: IntoIterator<Item = Value>>(items: I) -> Self {
        Self::Array(items.into_iter().collect())
    }
}

impl FromIterator<(String, Value)> for Value {
    fn from_iter<I: IntoIterator<Item = (String, Value)>>(items: I) -> Self {
        Self::Object(items.into_iter().collect())
    }
}

impl<I: Field> Index<I> for Value {
    type Output = Value;
    fn index(&self, index: I) -> &Value {
        self.get(index).unwrap_or(&Value::Null)
    }
}

impl<I: Field> IndexMut<I> for Value {
    fn index_mut(&mut self, index: I) -> &mut Value {
        index.insert(self)
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::String(value.into())
    }
}

impl From<&String> for Value {
    fn from(value: &String) -> Self {
        Self::String(value.clone())
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<Number> for Value {
    fn from(value: Number) -> Self {
        Self::Number(value)
    }
}

impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Number::from_f64(value).map_or(Self::Null, Self::Number)
    }
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(values: Vec<T>) -> Self {
        Self::Array(values.into_iter().map(Into::into).collect())
    }
}

impl From<Map<String, Value>> for Value {
    fn from(value: Map<String, Value>) -> Self {
        Self::Object(value)
    }
}

impl PartialEq<str> for Value {
    fn eq(&self, value: &str) -> bool {
        self.as_str() == Some(value)
    }
}
impl PartialEq<&str> for Value {
    fn eq(&self, value: &&str) -> bool {
        self.as_str() == Some(*value)
    }
}
impl PartialEq<String> for Value {
    fn eq(&self, value: &String) -> bool {
        self.as_str() == Some(value.as_str())
    }
}
impl PartialEq<bool> for &Value {
    fn eq(&self, value: &bool) -> bool {
        self.as_bool() == Some(*value)
    }
}

impl PartialEq<bool> for Value {
    fn eq(&self, value: &bool) -> bool {
        self.as_bool() == Some(*value)
    }
}

impl Serialize for Value {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(value) => serializer.serialize_bool(*value),
            Self::Number(value) => value.serialize(serializer),
            Self::String(value) => serializer.serialize_str(value),
            Self::Array(value) => value.serialize(serializer),
            Self::Object(value) => serializer.collect_map(value),
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        input.deserialize_any(decode::DataVisitor)
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        super::json_input::display(self, f)
    }
}

/// A semantic operand, or a serialized operand supplied at a caller boundary.
pub trait Input: Clone {
    fn semantic(&self) -> std::borrow::Cow<'_, Value>;
    fn edit_semantic<R>(&mut self, update: impl FnOnce(&mut Value) -> R) -> R;
}

impl Input for Value {
    fn semantic(&self) -> std::borrow::Cow<'_, Value> {
        std::borrow::Cow::Borrowed(self)
    }
    fn edit_semantic<R>(&mut self, update: impl FnOnce(&mut Value) -> R) -> R {
        update(self)
    }
}

impl AsRef<Value> for Value {
    fn as_ref(&self) -> &Value {
        self
    }
}

#[cfg(test)]
mod tests;
