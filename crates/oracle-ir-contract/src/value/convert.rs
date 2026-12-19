use super::{Value, encode::Encoder};
use oracle_ir::tree::{FromTree, ToTree, TreeError};
use serde::{Serialize, de::DeserializeOwned};
use std::fmt;

#[derive(Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl serde::de::Error for Error {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(message.to_string())
    }
}
impl serde::ser::Error for Error {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(message.to_string())
    }
}

impl From<TreeError> for Error {
    fn from(error: TreeError) -> Self {
        Self(error.to_string())
    }
}

/// Project a typed node into the in-memory semantic representation.
pub fn to_value<T: ToTree>(value: T) -> Result<Value, Error> {
    Ok(value.to_tree())
}

/// Read a typed node directly from its in-memory semantic representation.
pub fn from_value<T: FromTree>(value: impl AsRef<Value>) -> Result<T, Error> {
    Ok(T::from_tree(value.as_ref())?)
}

/// Project any Serde-serializable node, such as a type outside the IR
/// declarations, through the Serde encoder.
pub fn to_value_serde<T: Serialize>(value: T) -> Result<Value, Error> {
    value.serialize(Encoder)
}

/// Read any Serde-deserializable node through the Serde decoder.
pub fn from_value_serde<T: DeserializeOwned>(value: impl AsRef<Value>) -> Result<T, Error> {
    T::deserialize(value.as_ref())
}

/// Macro dispatch for already lowered operands.
#[doc(hidden)]
pub struct Operand<'a, T: ?Sized>(pub &'a T);

#[doc(hidden)]
pub trait LowerOperand {
    fn lower(self) -> Value;
}

/// Typed IR and other tree-convertible operands.
impl<T: ?Sized + ToTree> LowerOperand for &&Operand<'_, T> {
    fn lower(self) -> Value {
        self.0.to_tree()
    }
}

/// Any other serializable record, such as a report, goes through Serde.
impl<T: ?Sized + Serialize> LowerOperand for &Operand<'_, T> {
    fn lower(self) -> Value {
        to_value_serde(self.0).expect("semantic operand serializes")
    }
}

impl LowerOperand for &&&Operand<'_, Value> {
    fn lower(self) -> Value {
        self.0.clone()
    }
}

impl LowerOperand for &&&Operand<'_, &Value> {
    fn lower(self) -> Value {
        (*self.0).clone()
    }
}

impl LowerOperand for &&&Operand<'_, Vec<Value>> {
    fn lower(self) -> Value {
        Value::Array(self.0.clone())
    }
}

impl<const N: usize> LowerOperand for &&&Operand<'_, [Value; N]> {
    fn lower(self) -> Value {
        Value::Array(self.0.to_vec())
    }
}

impl LowerOperand for &&&Operand<'_, super::Map<String, Value>> {
    fn lower(self) -> Value {
        Value::Object(self.0.clone())
    }
}
