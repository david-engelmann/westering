//! A small JSON value model, a reader, and two printers.
//!
//! Every document westering reads or prints is a [`Value`]. Traces
//! and fixtures are read with [`parse`], and the detect and
//! intervene commands print their documents with
//! [`to_pretty_string`] followed by one newline. Both printers
//! write object keys in sorted order, so the same value always
//! prints the same bytes.
//!
//! # Example
//!
//! ```
//! use westering::json::{self, Value};
//!
//! let value = json::parse(r#"{"b": [1, 2.5], "a": "caf\u00e9"}"#).unwrap();
//! assert_eq!(value.get("a"), Some(&Value::Str("café".to_string())));
//! assert_eq!(
//!     json::to_compact_string(&value),
//!     r#"{"a": "caf\u00e9", "b": [1, 2.5]}"#
//! );
//! ```

use crate::pyjson;

/// One JSON value.
///
/// The derived equality is structural, so two objects holding the
/// same entries in a different order are not equal, and an
/// integer is never equal to a float of the same value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// The literal null.
    Null,
    /// The literal true or false.
    Bool(bool),
    /// An integer, held as its decimal text so an integer of any
    /// length survives exactly. The reader writes the text in
    /// canonical form, an optional minus sign and digits with no
    /// leading zero, and reads `-0` as `0`. The printers write the
    /// text as it stands.
    Int(String),
    /// A float. It may be infinite or NaN, read from the `NaN`,
    /// `Infinity`, and `-Infinity` literals or from a number literal
    /// too large for the float range.
    Float(f64),
    /// A string.
    Str(String),
    /// A list of values.
    List(Vec<Value>),
    /// An object, its entries in insertion order with at most one
    /// entry per key. A key repeated in a parsed document keeps the
    /// position of its first occurrence and the value of its last.
    Object(Vec<(String, Value)>),
}

impl Value {
    /// An integer value from a machine integer.
    pub fn int(value: i64) -> Value {
        Value::Int(value.to_string())
    }

    /// An object from its entries, in the order given. A key given
    /// twice keeps its first position and its last value.
    pub fn object(entries: Vec<(String, Value)>) -> Value {
        if entries.len() <= 8 {
            let mut out: Vec<(String, Value)> = Vec::with_capacity(entries.len());
            for (key, value) in entries {
                set_key(&mut out, key, value);
            }
            return Value::Object(out);
        }
        let mut out: Vec<(String, Value)> = Vec::with_capacity(entries.len());
        let mut index: std::collections::HashMap<String, usize> =
            std::collections::HashMap::with_capacity(entries.len());
        for (key, value) in entries {
            match index.get(&key).and_then(|&at| out.get_mut(at)) {
                Some(entry) => entry.1 = value,
                None => {
                    index.insert(key.clone(), out.len());
                    out.push((key, value));
                }
            }
        }
        Value::Object(out)
    }

    /// The value under a key of an object, or `None` when the key
    /// is absent or the value is not an object.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// Set a key of an object and return true. A key already present
    /// keeps its position and takes the new value, and a new key is
    /// added at the end. A value that is not an object is left
    /// unchanged, the new value is dropped, and the answer is false.
    pub fn set(&mut self, key: &str, value: Value) -> bool {
        match self {
            Value::Object(entries) => {
                set_key(entries, key.to_string(), value);
                true
            }
            _ => false,
        }
    }

    /// The items of a list, or `None` when the value is not a list.
    pub fn as_list(&self) -> Option<&Vec<Value>> {
        match self {
            Value::List(items) => Some(items),
            _ => None,
        }
    }

    /// The text of a string, or `None` when the value is not a
    /// string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// Whether the value is an object.
    pub fn is_object(&self) -> bool {
        matches!(self, Value::Object(_))
    }
}

fn set_key(entries: &mut Vec<(String, Value)>, key: String, value: Value) {
    for pair in entries.iter_mut() {
        if pair.0 == key {
            pair.1 = value;
            return;
        }
    }
    entries.push((key, value));
}

/// Displays the value as [`to_compact_string`] prints it.
impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&pyjson::dumps_compact(self))
    }
}

/// Drop containers iteratively on a heap work stack so dropping a
/// deeply nested value on a default thread stack never overflows.
impl Drop for Value {
    fn drop(&mut self) {
        fn drain_children(value: &mut Value, stack: &mut Vec<Value>) {
            match value {
                Value::List(items) => stack.append(items),
                Value::Object(entries) => {
                    for (_, item) in entries.drain(..) {
                        stack.push(item);
                    }
                }
                _ => {}
            }
        }
        let mut stack: Vec<Value> = Vec::new();
        drain_children(self, &mut stack);
        while let Some(mut next) = stack.pop() {
            drain_children(&mut next, &mut stack);
        }
    }
}

/// The reason [`parse`] refused a text.
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    /// The text is not one JSON document.
    #[error("the text does not parse as a JSON document")]
    Syntax,
    /// The document nests containers deeper than the reader's
    /// ceiling of 9994.
    #[error("the document is nested too deeply")]
    TooDeep,
}

/// Read one JSON document.
///
/// The reader takes standard JSON with whitespace around the
/// document, and also the `NaN`, `Infinity`, and `-Infinity`
/// literals. An integer of any length is kept exact, a number
/// literal too large for the float range reads as an infinite
/// float, and an escaped surrogate with no partner reads as
/// U+FFFD. A document whose deepest container path passes 9994
/// containers is refused with [`ParseError::TooDeep`], and any other
/// text that is not one JSON document with [`ParseError::Syntax`].
///
/// The reader and the printers recurse once per container on the
/// deepest path, so a document near the ceiling needs a thread
/// stack far larger than the default. The command line runs on a
/// thread with a stack of 512 MiB for that reason.
pub fn parse(text: &str) -> Result<Value, ParseError> {
    pyjson::parse(text)
}

/// Print a value on one line.
///
/// Object keys print in sorted order. Items are separated by a
/// comma and a space, and each key is followed by a colon and a
/// space. In a string, a quote and a backslash take a backslash,
/// a newline, carriage return, tab, backspace and form feed print
/// as `\n`, `\r`, `\t`, `\b` and `\f`, and every other character
/// outside printable ASCII is escaped as `\uXXXX` in lowercase hex,
/// with a surrogate pair for a character beyond the basic plane.
/// A float prints in the shortest digits that read
/// back to the same float, in positional form for a decimal
/// exponent from -4 to 15 and in exponent form otherwise, and the
/// non finite floats print as `NaN`, `Infinity`, and `-Infinity`.
/// This is the text `Display` prints for the value.
pub fn to_compact_string(value: &Value) -> String {
    pyjson::dumps_compact(value)
}

/// Print a value over several lines with a two space indent.
///
/// Each item of a non empty list or object stands on its own line,
/// indented two spaces deeper than its container, with object keys
/// in sorted order. An empty list or object prints as `[]` or `{}`,
/// and scalars print as [`to_compact_string`] prints them. No
/// trailing newline is written. The detect and intervene commands
/// print this form followed by one newline.
pub fn to_pretty_string(value: &Value) -> String {
    pyjson::dumps_indent2(value)
}
