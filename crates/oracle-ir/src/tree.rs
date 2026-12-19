//! Conversion between typed IR and a semantic value tree, generated from the
//! declarations at build time.
//!
//! The tree is the same shape the Serde derives write: records are objects
//! with fields in declaration order, `None` is null, plain enums name a unit
//! variant as a string and any other variant as a one-field object, and
//! enums declared `tag = "kind", content = "args"` hold `kind` and `args`.
//! Reading accepts those canonical forms: a missing optional field is `None`,
//! and a unit variant may carry a null operand. It refuses positional records,
//! positional tagged enums and numeric variant tags.
//!
//! Each conversion is generic over the tree, so a program with one tree type
//! compiles each type's conversion once.
use std::fmt;

/// A semantic value tree, such as the contract's `Value`.
pub trait Tree: Sized {
    fn null() -> Self;
    fn bool(value: bool) -> Self;
    fn unsigned(value: u64) -> Self;
    /// A negative integer.
    fn negative(value: i64) -> Self;
    /// A floating-point number. Typed IR never writes one.
    fn float(value: f64) -> Self;
    fn string(value: &str) -> Self;
    fn array(items: Vec<Self>) -> Self;
    /// A record with these distinct fields, in this order.
    fn object(fields: Vec<(&str, Self)>) -> Self;

    fn is_null(&self) -> bool;
    fn as_bool(&self) -> Option<bool>;
    /// An integer; a floating-point number is not one.
    fn as_integer(&self) -> Option<Integer>;
    fn as_str(&self) -> Option<&str>;
    fn as_array(&self) -> Option<&[Self]>;
    /// The number of fields of a record.
    fn fields(&self) -> Option<usize>;
    /// A field of a record.
    fn field(&self, name: &str) -> Option<&Self>;
    /// The name and value of a record with exactly one field.
    fn only_field(&self) -> Option<(&str, &Self)>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integer {
    Unsigned(u64),
    Negative(i64),
}

/// Write a typed node as a tree.
pub trait ToTree {
    fn to_tree<T: Tree>(&self) -> T;
}

/// Read a typed node from a tree.
pub trait FromTree: Sized {
    fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError>;

    /// The value of an absent field or tagged operand, if it may be absent:
    /// `None` for an option, as Serde reads a missing field.
    fn missing() -> Option<Self> {
        None
    }
}

/// Why a tree does not read as a type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeError {
    pub ty: &'static str,
    pub problem: &'static str,
    /// The field or variant concerned, when there is one.
    pub name: &'static str,
}

impl TreeError {
    pub fn new(ty: &'static str, problem: &'static str) -> Self {
        Self {
            ty,
            problem,
            name: "",
        }
    }

    pub fn named(ty: &'static str, problem: &'static str, name: &'static str) -> Self {
        Self { ty, problem, name }
    }
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.ty, self.problem)?;
        if !self.name.is_empty() {
            write!(f, " `{}`", self.name)?;
        }
        Ok(())
    }
}

impl std::error::Error for TreeError {}

/// A field of a record, or its value when absent.
pub fn field<T: Tree, F: FromTree>(
    tree: &T,
    ty: &'static str,
    name: &'static str,
) -> Result<F, TreeError> {
    match tree.field(name) {
        Some(value) => F::from_tree(value),
        None => F::missing().ok_or(TreeError::named(ty, "missing field", name)),
    }
}

/// A field of a record, or `default` when absent, as `#[serde(default)]` reads.
pub fn field_or<T: Tree, F: FromTree>(
    tree: &T,
    name: &'static str,
    default: F,
) -> Result<F, TreeError> {
    match tree.field(name) {
        Some(value) => F::from_tree(value),
        None => Ok(default),
    }
}

/// The operand of a non-unit tagged variant, or its value when absent.
pub fn operand<T: Tree, F: FromTree>(args: Option<&T>, ty: &'static str) -> Result<F, TreeError> {
    match args {
        Some(value) => F::from_tree(value),
        None => F::missing().ok_or(TreeError::named(ty, "missing field", "args")),
    }
}

/// A record, with no fields but `names` when `exact`.
pub fn record<T: Tree>(
    tree: &T,
    ty: &'static str,
    names: &[&str],
    exact: bool,
) -> Result<(), TreeError> {
    let Some(count) = tree.fields() else {
        return Err(TreeError::new(ty, "expected a record"));
    };
    if exact
        && names
            .iter()
            .filter(|name| tree.field(name).is_some())
            .count()
            != count
    {
        return Err(TreeError::new(ty, "unknown field"));
    }
    Ok(())
}

/// A list of exactly `N` items.
pub fn tuple<'t, T: Tree, const N: usize>(
    tree: &'t T,
    ty: &'static str,
) -> Result<&'t [T; N], TreeError> {
    tree.as_array()
        .and_then(|items| items.try_into().ok())
        .ok_or(TreeError::new(ty, "expected a list of fixed length"))
}

/// The operand of a unit variant, which may only be null.
pub fn unit<T: Tree>(tree: &T, ty: &'static str) -> Result<(), TreeError> {
    if tree.is_null() {
        Ok(())
    } else {
        Err(TreeError::new(ty, "expected a unit variant"))
    }
}

/// The variant a plain enum of unit variants names: `"A"`, or `{"A": null}`.
pub fn unit_variant<'t, T: Tree>(tree: &'t T, ty: &'static str) -> Result<&'t str, TreeError> {
    if let Some(name) = tree.as_str() {
        return Ok(name);
    }
    let Some((name, value)) = tree.only_field() else {
        return Err(TreeError::new(ty, "expected a variant name"));
    };
    unit(value, ty)?;
    Ok(name)
}

/// The `kind` of a tagged enum, and its `args` if present. `exact` refuses
/// other fields.
pub fn tagged<'t, T: Tree>(
    tree: &'t T,
    ty: &'static str,
    exact: bool,
) -> Result<(&'t str, Option<&'t T>), TreeError> {
    let Some(count) = tree.fields() else {
        return Err(TreeError::new(ty, "expected a record"));
    };
    let kind = match tree.field("kind") {
        Some(kind) => kind
            .as_str()
            .ok_or(TreeError::new(ty, "expected a variant name"))?,
        None => return Err(TreeError::named(ty, "missing field", "kind")),
    };
    let args = tree.field("args");
    if exact && count != 1 + usize::from(args.is_some()) {
        return Err(TreeError::new(ty, "unknown field"));
    }
    Ok((kind, args))
}

/// The `args` record or list a tagged variant with fields needs.
pub fn args<'t, T: Tree>(args: Option<&'t T>, ty: &'static str) -> Result<&'t T, TreeError> {
    args.ok_or(TreeError::named(ty, "missing field", "args"))
}

/// A record tagged by its variant: `{name: value}`.
pub fn variant<T: Tree>(name: &'static str, value: T) -> T {
    T::object(vec![(name, value)])
}

/// A tagged enum's record: `{kind, args}`.
pub fn kind<T: Tree>(name: &'static str, args: Option<T>) -> T {
    let mut fields = vec![("kind", T::string(name))];
    fields.extend(args.map(|args| ("args", args)));
    T::object(fields)
}

impl ToTree for bool {
    fn to_tree<T: Tree>(&self) -> T {
        T::bool(*self)
    }
}

impl FromTree for bool {
    fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
        tree.as_bool()
            .ok_or(TreeError::new("bool", "expected a boolean"))
    }
}

impl ToTree for String {
    fn to_tree<T: Tree>(&self) -> T {
        T::string(self)
    }
}

impl ToTree for str {
    fn to_tree<T: Tree>(&self) -> T {
        T::string(self)
    }
}

impl FromTree for String {
    fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
        tree.as_str()
            .map(str::to_string)
            .ok_or(TreeError::new("String", "expected a string"))
    }
}

macro_rules! integers {
    ($($ty:ident),+) => {$(
        impl ToTree for $ty {
            fn to_tree<T: Tree>(&self) -> T {
                match u64::try_from(*self) {
                    Ok(value) => T::unsigned(value),
                    // Only a negative value fails, and it fits in an i64.
                    Err(_) => T::negative(*self as i64),
                }
            }
        }

        impl FromTree for $ty {
            fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
                match tree.as_integer() {
                    Some(Integer::Unsigned(value)) => $ty::try_from(value).ok(),
                    Some(Integer::Negative(value)) => $ty::try_from(value).ok(),
                    None => None,
                }
                .ok_or(TreeError::new(stringify!($ty), "expected an integer in range"))
            }
        }
    )+};
}
integers!(u8, u16, u32, u64, usize, i8, i16, i32, i64);

impl ToTree for f64 {
    fn to_tree<T: Tree>(&self) -> T {
        T::float(*self)
    }
}

impl<V: ToTree> ToTree for Option<V> {
    fn to_tree<T: Tree>(&self) -> T {
        match self {
            Some(value) => value.to_tree(),
            None => T::null(),
        }
    }
}

impl<V: FromTree> FromTree for Option<V> {
    fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
        if tree.is_null() {
            Ok(None)
        } else {
            V::from_tree(tree).map(Some)
        }
    }

    fn missing() -> Option<Self> {
        Some(None)
    }
}

impl<V: ToTree> ToTree for Vec<V> {
    fn to_tree<T: Tree>(&self) -> T {
        T::array(self.iter().map(ToTree::to_tree).collect())
    }
}

impl<V: ToTree> ToTree for [V] {
    fn to_tree<T: Tree>(&self) -> T {
        T::array(self.iter().map(ToTree::to_tree).collect())
    }
}

impl<V: ToTree, const N: usize> ToTree for [V; N] {
    fn to_tree<T: Tree>(&self) -> T {
        self.as_slice().to_tree()
    }
}

impl<V: FromTree> FromTree for Vec<V> {
    fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
        tree.as_array()
            .ok_or(TreeError::new("Vec", "expected a list"))?
            .iter()
            .map(V::from_tree)
            .collect()
    }
}

impl<V: ToTree + ?Sized> ToTree for Box<V> {
    fn to_tree<T: Tree>(&self) -> T {
        (**self).to_tree()
    }
}

impl<V: FromTree> FromTree for Box<V> {
    fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
        V::from_tree(tree).map(Box::new)
    }

    fn missing() -> Option<Self> {
        V::missing().map(Box::new)
    }
}

impl<V: ToTree + ?Sized> ToTree for &V {
    fn to_tree<T: Tree>(&self) -> T {
        (**self).to_tree()
    }
}

impl<V: ToTree + ?Sized> ToTree for &mut V {
    fn to_tree<T: Tree>(&self) -> T {
        (**self).to_tree()
    }
}

impl<A: ToTree, B: ToTree> ToTree for (A, B) {
    fn to_tree<T: Tree>(&self) -> T {
        T::array(vec![self.0.to_tree(), self.1.to_tree()])
    }
}

impl<A: FromTree, B: FromTree> FromTree for (A, B) {
    fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
        let [a, b] = tuple(tree, "tuple")?;
        Ok((A::from_tree(a)?, B::from_tree(b)?))
    }
}

impl<K: AsRef<str>, V: ToTree> ToTree for std::collections::BTreeMap<K, V> {
    fn to_tree<T: Tree>(&self) -> T {
        T::object(
            self.iter()
                .map(|(name, value)| (name.as_ref(), value.to_tree()))
                .collect(),
        )
    }
}

impl<A: ToTree, B: ToTree, C: ToTree, D: ToTree> ToTree for (A, B, C, D) {
    fn to_tree<T: Tree>(&self) -> T {
        T::array(vec![
            self.0.to_tree(),
            self.1.to_tree(),
            self.2.to_tree(),
            self.3.to_tree(),
        ])
    }
}

impl<A: ToTree, B: ToTree, C: ToTree> ToTree for (A, B, C) {
    fn to_tree<T: Tree>(&self) -> T {
        T::array(vec![self.0.to_tree(), self.1.to_tree(), self.2.to_tree()])
    }
}

impl<A: FromTree, B: FromTree, C: FromTree> FromTree for (A, B, C) {
    fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
        let [a, b, c] = tuple(tree, "tuple")?;
        Ok((A::from_tree(a)?, B::from_tree(b)?, C::from_tree(c)?))
    }
}

/// Tree conversions for a type declared outside the IR declarations, such as a
/// compatibility payload that holds IR. List every field and variant, with a
/// binding name for each newtype variant's operand; the compiler checks the
/// lists are complete. `exact` refuses unknown fields, as
/// `deny_unknown_fields` does, and `field = value` reads an absent record
/// field as `value`, as `#[serde(default)]` does.
///
/// ```ignore
/// oracle_ir::tree_codec!(struct Arrival { controller, tapped = false });
/// oracle_ir::tree_codec!(enum State { Plain, Blocking(object), Attacking { player } });
/// ```
#[macro_export]
macro_rules! tree_codec {
    (exact struct $($rest:tt)+) => { $crate::tree_codec!(@struct true $($rest)+); };
    (struct $($rest:tt)+) => { $crate::tree_codec!(@struct false $($rest)+); };
    (exact enum $($rest:tt)+) => { $crate::tree_codec!(@enum true $($rest)+); };
    (enum $($rest:tt)+) => { $crate::tree_codec!(@enum false $($rest)+); };
    (@struct $exact:literal $name:ident { $($field:ident $(= $default:expr)?),* $(,)? }) => {
        impl $crate::tree::ToTree for $name {
            fn to_tree<T: $crate::tree::Tree>(&self) -> T {
                let Self { $($field),* } = self;
                $crate::tree_codec!(@record $($field),*)
            }
        }
        impl $crate::tree::FromTree for $name {
            fn from_tree<T: $crate::tree::Tree>(
                tree: &T,
            ) -> Result<Self, $crate::tree::TreeError> {
                $crate::tree_codec!(
                    @fields $exact, stringify!($name), tree, Self { $($field $(= $default)?),* }
                )
            }
        }
    };
    (@enum $exact:literal $name:ident {
        $($variant:ident $(($one:ident))? $({ $($field:ident),* $(,)? })?),* $(,)?
    }) => {
        impl $crate::tree::ToTree for $name {
            fn to_tree<T: $crate::tree::Tree>(&self) -> T {
                match self {$(
                    Self::$variant $(($one))? $({ $($field),* })? =>
                        $crate::tree_codec!(@write $variant $(($one))? $({ $($field),* })?),
                )*}
            }
        }
        impl $crate::tree::FromTree for $name {
            fn from_tree<T: $crate::tree::Tree>(
                tree: &T,
            ) -> Result<Self, $crate::tree::TreeError> {
                const TY: &str = stringify!($name);
                if let Some(name) = tree.as_str() {
                    $(if name == stringify!($variant) {
                        return $crate::tree_codec!(@unit $variant $(($one))? $({ $($field),* })?);
                    })*
                    return Err($crate::tree::TreeError::new(TY, "unknown unit variant"));
                }
                let Some((name, tree)) = tree.only_field() else {
                    return Err($crate::tree::TreeError::new(
                        TY,
                        "expected a variant name or a one-field record",
                    ));
                };
                $(if name == stringify!($variant) {
                    return $crate::tree_codec!(
                        @read $exact, TY, tree, $variant $(($one))? $({ $($field),* })?
                    );
                })*
                Err($crate::tree::TreeError::new(TY, "unknown variant"))
            }
        }
    };
    (@record $($field:ident),*) => {
        T::object(vec![$((stringify!($field), $crate::tree::ToTree::to_tree($field))),*])
    };
    (@fields $exact:literal, $ty:expr, $tree:ident,
        $($ctor:ident)::+ { $($field:ident $(= $default:expr)?),* }) => {{
        $crate::tree::record($tree, $ty, &[$(stringify!($field)),*], $exact)?;
        Ok($($ctor)::+ { $($field: $crate::tree_codec!(@get $tree, $ty, $field $(= $default)?)),* })
    }};
    (@get $tree:ident, $ty:expr, $field:ident) => {
        $crate::tree::field($tree, $ty, stringify!($field))?
    };
    (@get $tree:ident, $ty:expr, $field:ident = $default:expr) => {
        $crate::tree::field_or($tree, stringify!($field), $default)?
    };
    (@write $variant:ident) => { T::string(stringify!($variant)) };
    (@write $variant:ident ($one:ident)) => {
        $crate::tree::variant(stringify!($variant), $crate::tree::ToTree::to_tree($one))
    };
    (@write $variant:ident { $($field:ident),* }) => {
        $crate::tree::variant(stringify!($variant), $crate::tree_codec!(@record $($field),*))
    };
    (@unit $variant:ident) => { Ok(Self::$variant) };
    (@unit $variant:ident $($operand:tt)+) => {
        Err($crate::tree::TreeError::named(TY, "expected an operand for", stringify!($variant)))
    };
    (@read $exact:literal, $ty:ident, $tree:ident, $variant:ident) => {{
        $crate::tree::unit($tree, $ty)?;
        Ok(Self::$variant)
    }};
    (@read $exact:literal, $ty:ident, $tree:ident, $variant:ident ($one:ident)) => {
        Ok(Self::$variant($crate::tree::FromTree::from_tree($tree)?))
    };
    (@read $exact:literal, $ty:ident, $tree:ident, $variant:ident { $($field:ident),* }) => {
        $crate::tree_codec!(@fields $exact, $ty, $tree, Self::$variant { $($field),* })
    };
}

#[allow(clippy::match_single_binding, clippy::let_unit_value)]
mod generated {
    use super::*;
    include!(concat!(env!("OUT_DIR"), "/ir_tree.rs"));
}
