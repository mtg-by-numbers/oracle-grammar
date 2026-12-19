/// Construct a semantic node from record and list literals or a typed operand.
#[macro_export]
macro_rules! semantic_value {
    (@array [$($out:expr,)*]) => { vec![$($out,)*] };
    (@array [$($out:expr,)*] null $($rest:tt)*) => {
        $crate::semantic_value!(@array_next [$($out,)* $crate::value::Value::Null,] $($rest)*)
    };
    (@array [$($out:expr,)*] [$($inner:tt)*] $($rest:tt)*) => {
        $crate::semantic_value!(@array_next [$($out,)* $crate::semantic_value!([$($inner)*]),] $($rest)*)
    };
    (@array [$($out:expr,)*] {$($inner:tt)*} $($rest:tt)*) => {
        $crate::semantic_value!(@array_next [$($out,)* $crate::semantic_value!({$($inner)*}),] $($rest)*)
    };
    (@array [$($out:expr,)*] $next:expr, $($rest:tt)*) => {
        $crate::semantic_value!(@array [$($out,)* $crate::semantic_value!($next),] $($rest)*)
    };
    (@array [$($out:expr,)*] $next:expr) => {
        vec![$($out,)* $crate::semantic_value!($next)]
    };
    (@array_next [$($out:expr,)*] $(, $($rest:tt)*)?) => {
        $crate::semantic_value!(@array [$($out,)*] $($($rest)*)?)
    };
    (@fields $map:ident) => {};
    (@fields $map:ident $key:literal : $($rest:tt)+) => {
        $crate::semantic_value!(@field $map $key; $($rest)+)
    };
    (@fields $map:ident ($key:expr) : $($rest:tt)+) => {
        $crate::semantic_value!(@field $map $key; $($rest)+)
    };
    (@fields $map:ident $key:ident : $($rest:tt)+) => {
        $crate::semantic_value!(@field $map $key; $($rest)+)
    };
    (@field $map:ident $key:expr; null $($rest:tt)*) => {
        $map.insert(($key).into(), $crate::value::Value::Null);
        $crate::semantic_value!(@fields_next $map $($rest)*);
    };
    (@field $map:ident $key:expr; [$($inner:tt)*] $($rest:tt)*) => {
        $map.insert(($key).into(), $crate::semantic_value!([$($inner)*]));
        $crate::semantic_value!(@fields_next $map $($rest)*);
    };
    (@field $map:ident $key:expr; {$($inner:tt)*} $($rest:tt)*) => {
        $map.insert(($key).into(), $crate::semantic_value!({$($inner)*}));
        $crate::semantic_value!(@fields_next $map $($rest)*);
    };
    (@field $map:ident $key:expr; $value:expr, $($rest:tt)*) => {
        $map.insert(($key).into(), $crate::semantic_value!($value));
        $crate::semantic_value!(@fields $map $($rest)*);
    };
    (@field $map:ident $key:expr; $value:expr) => {
        $map.insert(($key).into(), $crate::semantic_value!($value));
    };
    (@fields_next $map:ident $(, $($rest:tt)*)?) => {
        $crate::semantic_value!(@fields $map $($($rest)*)?);
    };
    (null) => { $crate::value::Value::Null };
    ([$($items:tt)*]) => { $crate::value::Value::Array($crate::semantic_value!(@array [] $($items)*)) };
    ({}) => { $crate::value::Value::Object($crate::value::Map::new()) };
    ({$($fields:tt)+}) => {{
        let mut fields = $crate::value::Map::new();
        $crate::semantic_value!(@fields fields $($fields)+);
        $crate::value::Value::Object(fields)
    }};
    ($value:expr) => {{
        use $crate::value::LowerOperand as _;
        (&&&$crate::value::Operand(&$value)).lower()
    }};
}
