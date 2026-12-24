//! A JSON tree that keeps every object member in order, duplicates included, so the contract
//! reader can report duplicate keys that `serde_json::Value` would silently drop.

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

use crate::contract::diagnostic::{Code, Diagnostic};

/// A parsed JSON value.
#[derive(Debug, PartialEq)]
pub(crate) enum JsonValue {
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<JsonValue>),
    /// Members in document order, duplicates included.
    Object(Vec<(String, JsonValue)>),
}

/// A JSON number, remembering whether its lexeme was an integer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Number {
    /// A nonnegative integer lexeme that fits in `u64`.
    Unsigned(u64),
    /// A negative integer lexeme that fits in `i64`.
    Signed(i64),
    /// A lexeme with a fraction or exponent, `-0`, or an integer too large for 64 bits.
    Float(f64),
}

impl Number {
    /// The nearest `f64`, as parsing the lexeme as a decimal would give.
    pub(crate) fn to_f64(self) -> f64 {
        match self {
            Number::Unsigned(value) => value as f64,
            Number::Signed(value) => value as f64,
            Number::Float(value) => value,
        }
    }
}

impl JsonValue {
    /// The JSON type, with an article, for messages such as "found an array".
    pub(crate) fn kind_description(&self) -> &'static str {
        match self {
            JsonValue::Null => "null",
            JsonValue::Bool(_) => "a boolean",
            JsonValue::Number(_) => "a number",
            JsonValue::String(_) => "a string",
            JsonValue::Array(_) => "an array",
            JsonValue::Object(_) => "an object",
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(text) => Some(text),
            _ => None,
        }
    }

    /// The first member named `key`, when this is an object that has one.
    pub(crate) fn member(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(members) => {
                members.iter().find(|(name, _)| name == key).map(|(_, value)| value)
            }
            _ => None,
        }
    }
}

/// Parses one complete JSON document; anything but whitespace after it is an error.
pub(crate) fn parse(bytes: &[u8]) -> Result<JsonValue, Diagnostic> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    JsonValue::deserialize(&mut deserializer)
        .and_then(|value| deserializer.end().map(|()| value))
        .map_err(|error| {
            let message = format!("The contract is not well-formed JSON: {error}.");
            Diagnostic::contract(Code::Syntax, message, None)
        })
}

impl<'de> Deserialize<'de> for JsonValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(JsonValueVisitor)
    }
}

struct JsonValueVisitor;

impl<'de> Visitor<'de> for JsonValueVisitor {
    type Value = JsonValue;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_unit<E: serde::de::Error>(self) -> Result<JsonValue, E> {
        Ok(JsonValue::Null)
    }

    fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<JsonValue, E> {
        Ok(JsonValue::Bool(value))
    }

    fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<JsonValue, E> {
        Ok(JsonValue::Number(Number::Unsigned(value)))
    }

    fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<JsonValue, E> {
        Ok(JsonValue::Number(Number::Signed(value)))
    }

    fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<JsonValue, E> {
        Ok(JsonValue::Number(Number::Float(value)))
    }

    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<JsonValue, E> {
        Ok(JsonValue::String(value.to_owned()))
    }

    fn visit_string<E: serde::de::Error>(self, value: String) -> Result<JsonValue, E> {
        Ok(JsonValue::String(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<JsonValue, A::Error> {
        let mut elements = Vec::new();
        while let Some(element) = sequence.next_element()? {
            elements.push(element);
        }
        Ok(JsonValue::Array(elements))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<JsonValue, A::Error> {
        let mut members = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            members.push((key, map.next_value()?));
        }
        Ok(JsonValue::Object(members))
    }
}

#[cfg(test)]
mod tests {
    use super::{JsonValue, Number, parse};
    use crate::contract::diagnostic::Code;

    #[test]
    fn objects_keep_member_order_and_duplicates() {
        let value = parse(br#"{"b": 1, "a": null, "b": [true, "x"]}"#).unwrap();
        let expected = JsonValue::Object(vec![
            ("b".to_owned(), JsonValue::Number(Number::Unsigned(1))),
            ("a".to_owned(), JsonValue::Null),
            (
                "b".to_owned(),
                JsonValue::Array(vec![JsonValue::Bool(true), JsonValue::String("x".to_owned())]),
            ),
        ]);
        assert_eq!(value, expected);
    }

    #[test]
    fn numbers_keep_whether_the_lexeme_was_an_integer() {
        let cases = [
            ("1", Number::Unsigned(1)),
            ("18446744073709551615", Number::Unsigned(u64::MAX)),
            ("-1", Number::Signed(-1)),
            ("1.0", Number::Float(1.0)),
            ("1e0", Number::Float(1.0)),
            ("18446744073709551616", Number::Float(18_446_744_073_709_551_616.0)),
        ];
        for (lexeme, expected) in cases {
            assert_eq!(parse(lexeme.as_bytes()), Ok(JsonValue::Number(expected)), "{lexeme}");
        }
    }

    #[test]
    fn malformed_documents_are_syntax_errors_with_a_location() {
        for text in ["", "{", "[1,]", "{} {}", "\"\\x\"", "{\"a\" 1}"] {
            let diagnostic = parse(text.as_bytes()).unwrap_err();
            assert_eq!(diagnostic.code, Code::Syntax, "{text:?}");
            assert!(diagnostic.message.contains("line 1 column"), "{}", diagnostic.message);
        }
    }

    #[test]
    fn strings_must_be_utf8() {
        let diagnostic = parse(b"\"\xff\"").unwrap_err();
        assert_eq!(diagnostic.code, Code::Syntax);
    }
}
