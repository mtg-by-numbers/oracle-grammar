//! Shared bounded JSON input for native upgrades and the browser bridge.
use crate::value::Value;
use serde::Deserialize;

pub fn value(input: &str) -> Result<Value, String> {
    parse(input, 255)
}
/// An authoring document adds one object outside the exact semantic card.
pub fn wrapped_value(input: &str) -> Result<Value, String> {
    parse(input, 256)
}
fn parse(input: &str, maximum: usize) -> Result<Value, String> {
    if input.len() > 2 * 1024 * 1024 {
        return Err("JSON document exceeds 2 MiB".into());
    }
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for b in input.bytes() {
        if quoted {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                quoted = false;
            }
        } else {
            match b {
                b'"' => quoted = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > maximum {
                        return Err(format!("JSON nesting exceeds {maximum} levels"));
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => (),
            }
        }
    }
    let mut reader = serde_json::Deserializer::from_str(input);
    reader.disable_recursion_limit();
    let value = Value::deserialize(&mut reader).map_err(|e| e.to_string())?;
    reader.end().map_err(|e| e.to_string())?;
    Ok(value)
}

pub(crate) fn display(
    value: &crate::value::Value,
    output: &mut std::fmt::Formatter<'_>,
) -> std::fmt::Result {
    let text = serde_json::to_string(value).map_err(|_| std::fmt::Error)?;
    output.write_str(&text)
}

impl crate::value::Input for serde_json::Value {
    fn semantic(&self) -> std::borrow::Cow<'_, Value> {
        std::borrow::Cow::Owned(
            crate::value::to_value_serde(self).expect("JSON value has a semantic representation"),
        )
    }

    fn edit_semantic<R>(&mut self, update: impl FnOnce(&mut Value) -> R) -> R {
        let mut value = self.semantic().into_owned();
        let result = update(&mut value);
        *self = value.to_json();
        result
    }
}

impl Value {
    /// Convert an in-memory semantic result to a JSON value at a caller boundary.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).expect("semantic value has a JSON representation")
    }
}
