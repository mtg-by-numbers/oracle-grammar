use super::{Error, Map, Value};
use serde::ser::{self, Serialize, Serializer};

pub(super) struct Encoder;

macro_rules! scalars {
    ($($method:ident($ty:ty)),+ $(,)?) => {$(
        fn $method(self, value: $ty) -> Result<Value, Error> {
            Ok(Value::from(value))
        }
    )+};
}

impl Serializer for Encoder {
    type Ok = Value;
    type Error = Error;
    type SerializeSeq = List;
    type SerializeTuple = List;
    type SerializeTupleStruct = List;
    type SerializeTupleVariant = List;
    type SerializeMap = Record;
    type SerializeStruct = Record;
    type SerializeStructVariant = Record;

    scalars! {
        serialize_bool(bool), serialize_i8(i8), serialize_i16(i16), serialize_i32(i32),
        serialize_i64(i64), serialize_u8(u8), serialize_u16(u16), serialize_u32(u32),
        serialize_u64(u64), serialize_f64(f64), serialize_str(&str),
    }

    fn serialize_i128(self, value: i128) -> Result<Value, Error> {
        if let Ok(value) = i64::try_from(value) {
            self.serialize_i64(value)
        } else if let Ok(value) = u64::try_from(value) {
            self.serialize_u64(value)
        } else {
            Err(ser::Error::custom("integer outside semantic value range"))
        }
    }
    fn serialize_u128(self, value: u128) -> Result<Value, Error> {
        self.serialize_u64(u64::try_from(value).map_err(<Error as ser::Error>::custom)?)
    }
    fn serialize_f32(self, value: f32) -> Result<Value, Error> {
        self.serialize_f64(f64::from(value))
    }
    fn serialize_char(self, value: char) -> Result<Value, Error> {
        Ok(Value::String(value.to_string()))
    }
    fn serialize_bytes(self, value: &[u8]) -> Result<Value, Error> {
        Ok(Value::Array(
            value.iter().copied().map(Value::from).collect(),
        ))
    }
    fn serialize_unit(self) -> Result<Value, Error> {
        Ok(Value::Null)
    }
    fn serialize_none(self) -> Result<Value, Error> {
        self.serialize_unit()
    }
    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<Value, Error> {
        value.serialize(self)
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Value, Error> {
        self.serialize_unit()
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
    ) -> Result<Value, Error> {
        self.serialize_str(name)
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<Value, Error> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        value: &T,
    ) -> Result<Value, Error> {
        Ok(tag(name, value.serialize(self)?))
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<List, Error> {
        Ok(List::new(len.unwrap_or(0), None))
    }
    fn serialize_tuple(self, len: usize) -> Result<List, Error> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_struct(self, _: &'static str, len: usize) -> Result<List, Error> {
        self.serialize_tuple(len)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        len: usize,
    ) -> Result<List, Error> {
        Ok(List::new(len, Some(name)))
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Record, Error> {
        Ok(Record::new(len.unwrap_or(0), None))
    }
    fn serialize_struct(self, _: &'static str, len: usize) -> Result<Record, Error> {
        self.serialize_map(Some(len))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        len: usize,
    ) -> Result<Record, Error> {
        Ok(Record::new(len, Some(name)))
    }
}

fn tag(name: &str, value: Value) -> Value {
    Value::Object([(name.into(), value)].into_iter().collect())
}

pub(super) struct List {
    items: Vec<Value>,
    variant: Option<&'static str>,
}

impl List {
    fn new(len: usize, variant: Option<&'static str>) -> Self {
        Self {
            items: Vec::with_capacity(len.min(4096)),
            variant,
        }
    }
    fn push<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Error> {
        self.items.push(value.serialize(Encoder)?);
        Ok(())
    }
    fn finish(self) -> Result<Value, Error> {
        let value = Value::Array(self.items);
        Ok(match self.variant {
            Some(name) => tag(name, value),
            None => value,
        })
    }
}

macro_rules! list {
    ($impl:ident, $push:ident) => {
        impl ser::$impl for List {
            type Ok = Value;
            type Error = Error;
            fn $push<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Error> {
                self.push(value)
            }
            fn end(self) -> Result<Value, Error> {
                self.finish()
            }
        }
    };
}
list!(SerializeSeq, serialize_element);
list!(SerializeTuple, serialize_element);
list!(SerializeTupleStruct, serialize_field);
list!(SerializeTupleVariant, serialize_field);

pub(super) struct Record {
    fields: Map<String, Value>,
    pending: Option<String>,
    variant: Option<&'static str>,
}

impl Record {
    fn new(len: usize, variant: Option<&'static str>) -> Self {
        Self {
            fields: Map::with_capacity(len.min(4096)),
            pending: None,
            variant,
        }
    }
    fn field<T: ?Sized + Serialize>(&mut self, key: String, value: &T) -> Result<(), Error> {
        self.fields.insert(key, value.serialize(Encoder)?);
        Ok(())
    }
    fn finish(self) -> Result<Value, Error> {
        if self.pending.is_some() {
            return Err(ser::Error::custom("record missing a field value"));
        }
        let value = Value::Object(self.fields);
        Ok(match self.variant {
            Some(name) => tag(name, value),
            None => value,
        })
    }
}

impl ser::SerializeMap for Record {
    type Ok = Value;
    type Error = Error;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Error> {
        if self.pending.is_some() {
            return Err(ser::Error::custom("record missing a field value"));
        }
        self.pending = Some(match key.serialize(Encoder)? {
            Value::String(key) => key,
            Value::Number(number) => number.to_string(),
            Value::Bool(flag) => flag.to_string(),
            _ => return Err(ser::Error::custom("record key must be text or a scalar")),
        });
        Ok(())
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Error> {
        let key = self
            .pending
            .take()
            .ok_or_else(|| <Error as ser::Error>::custom("record missing a field key"))?;
        self.field(key, value)
    }
    fn end(self) -> Result<Value, Error> {
        self.finish()
    }
}

macro_rules! record {
    ($impl:ident) => {
        impl ser::$impl for Record {
            type Ok = Value;
            type Error = Error;
            fn serialize_field<T: ?Sized + Serialize>(
                &mut self,
                key: &'static str,
                value: &T,
            ) -> Result<(), Error> {
                self.field(key.into(), value)
            }
            fn end(self) -> Result<Value, Error> {
                self.finish()
            }
        }
    };
}
record!(SerializeStruct);
record!(SerializeStructVariant);
