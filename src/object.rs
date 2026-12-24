use std::collections::BTreeMap;

use crate::codec::{Decode, Encode};
use crate::error::DecodeError;
use crate::value::Value;

/// An object field that may be omitted and, when present, may be `null`.
///
/// Optionality and nullability are independent in Convex: a backend can tell a missing key from
/// an explicit `null`. Generated code uses `Field<Option<T>>` for a field that is both optional
/// and nullable, so all three states stay distinct:
///
/// | Value                   | Wire           |
/// | ----------------------- | -------------- |
/// | `Field::Omitted`        | key left out   |
/// | `Field::Value(None)`    | `"key": null`  |
/// | `Field::Value(Some(x))` | `"key": x`     |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Field<T> {
    /// The key is absent.
    #[default]
    Omitted,
    /// The key is present with this value.
    Value(T),
}

impl<T> Field<T> {
    /// Whether the key is absent.
    #[must_use]
    pub fn is_omitted(&self) -> bool {
        matches!(self, Field::Omitted)
    }

    /// Borrows the value, keeping the presence.
    #[must_use]
    pub fn as_ref(&self) -> Field<&T> {
        match self {
            Field::Omitted => Field::Omitted,
            Field::Value(value) => Field::Value(value),
        }
    }

    /// The value when present, `None` when omitted.
    #[must_use]
    pub fn into_option(self) -> Option<T> {
        match self {
            Field::Omitted => None,
            Field::Value(value) => Some(value),
        }
    }
}

/// Builds a Convex object field by field, with each field's presence stated explicitly.
///
/// Generated `Encode` implementations use it; it is public so handwritten ones can too.
///
/// ```
/// use rust_convex::{Field, ObjectEncoder, Value};
///
/// let mut object = ObjectEncoder::new();
/// object.required("title", "Lisbon");
/// object.required("cursor", &None::<String>);
/// object.optional("note", None::<&String>);
/// object.field("emoji", &Field::<Option<String>>::Omitted);
/// assert_eq!(object.finish().to_json()?, r#"{"cursor":null,"title":"Lisbon"}"#);
/// # Ok::<(), rust_convex::EncodeError>(())
/// ```
#[derive(Debug, Default)]
pub struct ObjectEncoder {
    fields: BTreeMap<String, Value>,
}

impl ObjectEncoder {
    /// An empty object.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes a field that is always present. A `None` passed here is sent as `null`.
    pub fn required<T: Encode + ?Sized>(&mut self, key: &str, value: &T) {
        self.fields.insert(key.to_owned(), value.encode());
    }

    /// Writes a field that is left out when `value` is `None`.
    pub fn optional<T: Encode + ?Sized>(&mut self, key: &str, value: Option<&T>) {
        if let Some(value) = value {
            self.required(key, value);
        }
    }

    /// Writes a field that is left out when [`Field::Omitted`].
    pub fn field<T: Encode>(&mut self, key: &str, value: &Field<T>) {
        if let Field::Value(value) = value {
            self.required(key, value);
        }
    }

    /// The finished object.
    #[must_use]
    pub fn finish(self) -> Value {
        Value::Object(self.fields)
    }
}

/// Reads a Convex object field by field, with each field's presence stated explicitly.
///
/// Generated `Decode` implementations use it; it is public so handwritten ones can too. Keys the
/// reader never asks for are ignored, so a backend that adds a field does not break a client.
///
/// ```
/// use rust_convex::{Field, ObjectDecoder, Value};
///
/// let mut object = ObjectDecoder::new(Value::from_json(r#"{"title": "Lisbon", "emoji": null}"#)?)?;
/// let title: String = object.required("title")?;
/// let note: Option<String> = object.optional("note")?;
/// let emoji: Field<Option<String>> = object.field("emoji")?;
/// assert_eq!((title.as_str(), note, emoji), ("Lisbon", None, Field::Value(None)));
/// # Ok::<(), rust_convex::DecodeError>(())
/// ```
#[derive(Debug)]
pub struct ObjectDecoder {
    fields: BTreeMap<String, Value>,
}

impl ObjectDecoder {
    /// Starts reading `value`.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] when `value` is not an object.
    pub fn new(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Object(fields) => Ok(Self { fields }),
            other => Err(DecodeError::unexpected("object", &other)),
        }
    }

    /// Reads a field that must be present. For a nullable field, `T` is an `Option`.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] when the key is absent or its value does not decode as `T`.
    pub fn required<T: Decode>(&mut self, key: &str) -> Result<T, DecodeError> {
        let value = self.fields.remove(key).ok_or_else(|| DecodeError::missing_field(key))?;
        T::decode(value).map_err(|error| error.at_key(key))
    }

    /// Reads a field that may be absent but, when present, is not `null`.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] when the value is present but does not decode as `T`, including
    /// an explicit `null` for a `T` that does not accept it.
    pub fn optional<T: Decode>(&mut self, key: &str) -> Result<Option<T>, DecodeError> {
        self.fields
            .remove(key)
            .map(|value| T::decode(value).map_err(|error| error.at_key(key)))
            .transpose()
    }

    /// Reads a field that may be absent and, for a nullable `T`, may be `null`.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] when the value is present but does not decode as `T`.
    pub fn field<T: Decode>(&mut self, key: &str) -> Result<Field<T>, DecodeError> {
        Ok(match self.optional(key)? {
            Some(value) => Field::Value(value),
            None => Field::Omitted,
        })
    }

    /// The value of a field a union selects its variant by, without consuming it.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] when the key is absent.
    pub fn discriminant(&self, key: &str) -> Result<&Value, DecodeError> {
        self.fields.get(key).ok_or_else(|| DecodeError::missing_field(key))
    }

    /// Decodes the fields not yet read as one `T`, such as the variant a discriminant selected.
    ///
    /// # Errors
    ///
    /// Returns the [`DecodeError`] that decoding `T` reports.
    pub fn decode<T: Decode>(self) -> Result<T, DecodeError> {
        T::decode(Value::Object(self.fields))
    }
}
