use std::collections::BTreeMap;
use std::fmt;

use crate::error::{DecodeError, EncodeError};

/// Any Convex value, with every distinction the Convex wire format makes.
///
/// Generated code uses `Value` only where the contract is explicitly `dynamic`; everywhere else a
/// position has its own Rust type. `Value` is also what [`Encode`](crate::Encode) produces and
/// [`Decode`](crate::Decode) consumes.
///
/// Equality follows `f64` equality, so `Float64(NaN)` is not equal to itself and `Float64(-0.0)`
/// equals `Float64(0.0)`, although the two zeros encode differently.
///
/// ```
/// use rust_convex::Value;
///
/// let value = Value::from_json(r#"{"count": {"$integer": "BQAAAAAAAAA="}, "ratio": 0.5}"#)?;
/// let Value::Object(fields) = &value else { unreachable!() };
/// assert_eq!(fields["count"], Value::Int64(5));
/// assert_eq!(fields["ratio"], Value::Float64(0.5));
/// assert_eq!(value.to_json()?, r#"{"count":{"$integer":"BQAAAAAAAAA="},"ratio":0.5}"#);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Explicit `null`, which is different from a missing object key.
    Null,
    /// A boolean.
    Boolean(bool),
    /// A signed 64-bit integer, distinct from a Float64 with the same numeric value.
    Int64(i64),
    /// An IEEE 754 double, including NaN, the infinities, and negative zero.
    Float64(f64),
    /// A UTF-8 string.
    String(String),
    /// A byte string, distinct from an array of numbers or a base64 string.
    Bytes(Vec<u8>),
    /// An ordered array.
    Array(Vec<Value>),
    /// An object keyed by exact wire field names.
    Object(BTreeMap<String, Value>),
}

/// The wire kind of a [`Value`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueKind {
    /// `null`.
    Null,
    /// A boolean.
    Boolean,
    /// A signed 64-bit integer.
    Int64,
    /// A Float64.
    Float64,
    /// A string.
    String,
    /// A byte string.
    Bytes,
    /// An array.
    Array,
    /// An object.
    Object,
}

impl Value {
    /// Parses Convex-encoded JSON, the lossless encoding Convex uses for function arguments and
    /// results.
    ///
    /// JSON numbers are Float64 values. A single-member object `{"$integer": …}` is an Int64
    /// (base64 of 8 little-endian bytes), `{"$float": …}` is a NaN, infinite, or negative-zero
    /// Float64 (8 little-endian bytes), and `{"$bytes": …}` is a byte string; base64 must be
    /// canonical, with padding.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] for invalid JSON, a duplicate object key, any other object key
    /// that is not a Convex field name (one beginning with `$`, containing a character other than
    /// printable ASCII, or longer than 1024 characters), an envelope with the wrong length or
    /// non-canonical base64, or a `$float` envelope holding a value that JSON numbers can express.
    pub fn from_json(json: &str) -> Result<Value, DecodeError> {
        crate::json::parse(json)
    }

    /// Writes this value as Convex-encoded JSON, with object keys in sorted order.
    ///
    /// Finite Float64 values other than negative zero are JSON numbers; NaN, the infinities, and
    /// negative zero use `$float`. Int64 values use `$integer` and byte strings `$bytes`.
    ///
    /// # Errors
    ///
    /// Returns an [`EncodeError`] when an object key is not a Convex field name: it begins with
    /// `$`, which Convex would read as an envelope, contains a character other than printable
    /// ASCII, or is longer than 1024 characters.
    pub fn to_json(&self) -> Result<String, EncodeError> {
        crate::json::write(self)
    }

    /// The wire kind of this value.
    #[must_use]
    pub fn kind(&self) -> ValueKind {
        match self {
            Value::Null => ValueKind::Null,
            Value::Boolean(_) => ValueKind::Boolean,
            Value::Int64(_) => ValueKind::Int64,
            Value::Float64(_) => ValueKind::Float64,
            Value::String(_) => ValueKind::String,
            Value::Bytes(_) => ValueKind::Bytes,
            Value::Array(_) => ValueKind::Array,
            Value::Object(_) => ValueKind::Object,
        }
    }
}

impl fmt::Display for ValueKind {
    /// The kind's lowercase name, as error messages use it: `null`, `boolean`, `int64`,
    /// `float64`, `string`, `bytes`, `array`, or `object`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            ValueKind::Null => "null",
            ValueKind::Boolean => "boolean",
            ValueKind::Int64 => "int64",
            ValueKind::Float64 => "float64",
            ValueKind::String => "string",
            ValueKind::Bytes => "bytes",
            ValueKind::Array => "array",
            ValueKind::Object => "object",
        })
    }
}
