//! The semantic value is the tree typed IR converts to and from.
use super::{Map, Value};
use oracle_ir::tree::{Integer, ToTree, Tree};

/// A semantic value written into another tree, such as an operand of `node!`.
impl ToTree for Value {
    fn to_tree<T: Tree>(&self) -> T {
        match self {
            Self::Null => T::null(),
            Self::Bool(value) => T::bool(*value),
            Self::Number(number) => match (number.as_u64(), number.as_i64()) {
                (Some(value), _) => T::unsigned(value),
                (None, Some(value)) => T::negative(value),
                (None, None) => T::float(number.as_f64().unwrap_or_default()),
            },
            Self::String(value) => T::string(value),
            Self::Array(items) => T::array(items.iter().map(ToTree::to_tree).collect()),
            Self::Object(fields) => T::object(
                fields
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.to_tree()))
                    .collect(),
            ),
        }
    }
}

impl Tree for Value {
    fn null() -> Self {
        Self::Null
    }
    fn bool(value: bool) -> Self {
        Self::Bool(value)
    }
    fn unsigned(value: u64) -> Self {
        value.into()
    }
    fn negative(value: i64) -> Self {
        value.into()
    }
    fn float(value: f64) -> Self {
        super::Number::from_f64(value).map_or(Self::Null, Self::Number)
    }
    fn string(value: &str) -> Self {
        Self::String(value.to_string())
    }
    fn array(items: Vec<Self>) -> Self {
        Self::Array(items)
    }
    fn object(fields: Vec<(&str, Self)>) -> Self {
        let distinct = if fields.len() <= 16 {
            let names = || fields.iter().map(|(name, _)| *name);
            names()
                .enumerate()
                .all(|(index, name)| names().take(index).all(|other| other != name))
        } else {
            let mut seen = std::collections::HashSet::with_capacity(fields.len());
            fields.iter().all(|(name, _)| seen.insert(*name))
        };
        let fields = fields
            .into_iter()
            .map(|(name, value)| (name.to_string(), value));
        // A repeated name keeps its first position and last value, as inserting does.
        Self::Object(if distinct {
            Map::from_unique(fields.collect())
        } else {
            fields.collect()
        })
    }

    fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }
    fn as_integer(&self) -> Option<Integer> {
        let Self::Number(number) = self else {
            return None;
        };
        if number.is_f64() {
            return None;
        }
        Some(match number.as_u64() {
            Some(value) => Integer::Unsigned(value),
            None => Integer::Negative(number.as_i64()?),
        })
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }
    fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }
    fn fields(&self) -> Option<usize> {
        match self {
            Self::Object(fields) => Some(fields.len()),
            _ => None,
        }
    }
    fn field(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Object(fields) => fields.get(name),
            _ => None,
        }
    }
    fn only_field(&self) -> Option<(&str, &Self)> {
        match self {
            Self::Object(fields) if fields.len() == 1 => fields
                .iter()
                .next()
                .map(|(name, value)| (name.as_str(), value)),
            _ => None,
        }
    }
}
