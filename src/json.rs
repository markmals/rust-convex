//! Convex-encoded JSON: the lossless text form of [`Value`].
//!
//! The encoding matches `convexToJson` and `jsonToConvex` in the official `convex` npm package.
//! JSON numbers are Float64. Three single-member envelope objects carry what JSON cannot:
//! `$integer` (Int64), `$float` (NaN, the infinities, and negative zero), and `$bytes`, each
//! holding canonical, padded base64; Int64 and Float64 envelopes hold 8 little-endian bytes. Every
//! other object key must be a Convex field name (see [`KeyProblem`]), in both directions.

use std::collections::BTreeMap;
use std::fmt::{self, Write};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

use crate::error::{DecodeError, EncodeError, KeyProblem, PathSegment};
use crate::value::Value;

pub(crate) fn parse(json: &str) -> Result<Value, DecodeError> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    let WireValue(value) = WireValue::deserialize(&mut deserializer)
        .map_err(|error| DecodeError::syntax(error.to_string()))?;
    deserializer.end().map_err(|error| DecodeError::syntax(error.to_string()))?;
    Ok(value)
}

pub(crate) fn write(value: &Value) -> Result<String, EncodeError> {
    let mut output = String::new();
    write_value(value, &mut output)?;
    Ok(output)
}

/// Whether a Float64 needs the `$float` envelope because a JSON number cannot express it.
fn is_special(number: f64) -> bool {
    !number.is_finite() || (number == 0.0 && number.is_sign_negative())
}

struct WireValue(Value);

impl<'de> Deserialize<'de> for WireValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(WireVisitor).map(WireValue)
    }
}

struct WireVisitor;

impl<'de> Visitor<'de> for WireVisitor {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a Convex-encoded JSON value")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E: de::Error>(self, flag: bool) -> Result<Value, E> {
        Ok(Value::Boolean(flag))
    }

    // Every JSON number is a Float64, as it is in JavaScript, however it is written.
    #[expect(clippy::cast_precision_loss, reason = "JSON numbers are Float64 values")]
    fn visit_i64<E: de::Error>(self, number: i64) -> Result<Value, E> {
        Ok(Value::Float64(number as f64))
    }

    #[expect(clippy::cast_precision_loss, reason = "JSON numbers are Float64 values")]
    fn visit_u64<E: de::Error>(self, number: u64) -> Result<Value, E> {
        Ok(Value::Float64(number as f64))
    }

    fn visit_f64<E: de::Error>(self, number: f64) -> Result<Value, E> {
        Ok(Value::Float64(number))
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Value, E> {
        Ok(Value::String(text.to_owned()))
    }

    fn visit_string<E: de::Error>(self, text: String) -> Result<Value, E> {
        Ok(Value::String(text))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Value, A::Error> {
        let mut elements = Vec::with_capacity(sequence.size_hint().unwrap_or(0));
        while let Some(WireValue(element)) = sequence.next_element()? {
            elements.push(element);
        }
        Ok(Value::Array(elements))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut fields = BTreeMap::new();
        while let Some(key) = map.next_key::<String>()? {
            let WireValue(value) = map.next_value()?;
            if let Some(key) = insert_unique(&mut fields, key, value) {
                return Err(de::Error::custom(format_args!("duplicate object key `{key}`")));
            }
        }
        interpret_object(fields).map_err(de::Error::custom)
    }
}

/// Inserts a field, returning its key back when the object already had one with that name.
fn insert_unique(
    fields: &mut BTreeMap<String, Value>,
    key: String,
    value: Value,
) -> Option<String> {
    use std::collections::btree_map::Entry;
    match fields.entry(key) {
        Entry::Vacant(entry) => {
            entry.insert(value);
            None
        }
        Entry::Occupied(entry) => Some(entry.key().clone()),
    }
}

/// Decodes a scalar envelope, or returns an ordinary object after checking for reserved keys.
fn interpret_object(mut fields: BTreeMap<String, Value>) -> Result<Value, String> {
    if fields.len() == 1
        && let Some((key, value)) = fields.pop_first()
    {
        match key.as_str() {
            "$integer" => return decode_integer(&value),
            "$float" => return decode_float(&value),
            "$bytes" => return envelope_bytes("$bytes", &value).map(Value::Bytes),
            _ => {
                fields.insert(key, value);
            }
        }
    }
    for key in fields.keys() {
        if let Some(problem) = KeyProblem::of(key) {
            return Err(match problem {
                KeyProblem::ReservedPrefix => {
                    format!("object key {key:?} is not a Convex envelope and is reserved")
                }
                KeyProblem::TooLong => format!("an object key {}", problem.describe()),
                KeyProblem::InvalidCharacter => {
                    format!("object key {key:?} {}", problem.describe())
                }
            });
        }
    }
    Ok(Value::Object(fields))
}

fn decode_integer(value: &Value) -> Result<Value, String> {
    let bytes = envelope_bytes("$integer", value)?;
    let bytes: [u8; 8] =
        bytes.try_into().map_err(|_| "`$integer` must hold exactly 8 bytes".to_owned())?;
    Ok(Value::Int64(i64::from_le_bytes(bytes)))
}

fn decode_float(value: &Value) -> Result<Value, String> {
    let bytes = envelope_bytes("$float", value)?;
    let bytes: [u8; 8] =
        bytes.try_into().map_err(|_| "`$float` must hold exactly 8 bytes".to_owned())?;
    let number = f64::from_le_bytes(bytes);
    if is_special(number) {
        Ok(Value::Float64(number))
    } else {
        Err("`$float` may only hold NaN, an infinity, or negative zero; other values are JSON numbers"
            .to_owned())
    }
}

fn envelope_bytes(key: &str, value: &Value) -> Result<Vec<u8>, String> {
    let Value::String(encoded) = value else {
        return Err(format!("`{key}` must hold a base64 string"));
    };
    BASE64.decode(encoded).map_err(|_| format!("`{key}` must hold canonical, padded base64"))
}

fn write_value(value: &Value, output: &mut String) -> Result<(), EncodeError> {
    match value {
        Value::Null => output.push_str("null"),
        Value::Boolean(flag) => output.push_str(if *flag { "true" } else { "false" }),
        Value::Int64(number) => write_envelope("$integer", &number.to_le_bytes(), output),
        Value::Float64(number) if is_special(*number) => {
            write_envelope("$float", &number.to_le_bytes(), output);
        }
        // `Debug` prints the shortest text that parses back to the same double, always as a JSON
        // number (`1.0`, `1e300`); writing to a `String` cannot fail.
        Value::Float64(number) => {
            let _ = write!(output, "{number:?}");
        }
        Value::String(text) => write_string(text, output),
        Value::Bytes(bytes) => write_envelope("$bytes", bytes, output),
        Value::Array(elements) => write_array(elements, output)?,
        Value::Object(fields) => write_object(fields, output)?,
    }
    Ok(())
}

fn write_array(elements: &[Value], output: &mut String) -> Result<(), EncodeError> {
    output.push('[');
    for (index, element) in elements.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        write_value(element, output)
            .map_err(|error| error.at_segment(PathSegment::Index(index)))?;
    }
    output.push(']');
    Ok(())
}

fn write_object(fields: &BTreeMap<String, Value>, output: &mut String) -> Result<(), EncodeError> {
    output.push('{');
    for (position, (key, value)) in fields.iter().enumerate() {
        if let Some(problem) = KeyProblem::of(key) {
            return Err(EncodeError::invalid_key(key, problem));
        }
        if position > 0 {
            output.push(',');
        }
        write_string(key, output);
        output.push(':');
        write_value(value, output)
            .map_err(|error| error.at_segment(PathSegment::Key(key.clone())))?;
    }
    output.push('}');
    Ok(())
}

fn write_envelope(key: &str, bytes: &[u8], output: &mut String) {
    output.push_str("{\"");
    output.push_str(key);
    output.push_str("\":\"");
    BASE64.encode_string(bytes, output);
    output.push_str("\"}");
}

/// Writes a JSON string literal, escaping what RFC 8259 requires.
fn write_string(text: &str, output: &mut String) {
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                let _ = write!(output, "\\u{:04x}", u32::from(control));
            }
            other => output.push(other),
        }
    }
    output.push('"');
}

#[cfg(test)]
mod tests {
    use super::{parse, write};
    use crate::value::Value;

    #[test]
    fn escapes_strings_and_round_trips_them() {
        let text =
            "quote \" backslash \\ newline \n tab \t bell \u{7} line separator \u{2028} é 🦀";
        let json = write(&Value::String(text.to_owned())).expect("strings always encode");
        assert_eq!(
            json,
            "\"quote \\\" backslash \\\\ newline \\n tab \\t bell \\u0007 line separator \u{2028} é 🦀\""
        );
        assert_eq!(parse(&json), Ok(Value::String(text.to_owned())));
    }

    #[test]
    fn rejects_trailing_content() {
        assert!(parse("1 2").is_err());
    }

    #[test]
    fn large_integers_written_as_json_are_float64() {
        assert_eq!(parse("18446744073709551616"), Ok(Value::Float64(18_446_744_073_709_551_616.0)));
        assert_eq!(parse("-9007199254740993"), Ok(Value::Float64(-9_007_199_254_740_992.0)));
    }
}
