use std::collections::BTreeMap;

use crate::error::DecodeError;
use crate::value::Value;

/// Converts a Rust value into the Convex value it stands for.
///
/// Implementations preserve wire meaning: an `i64` becomes an Int64, never a Float64, and a
/// `Vec<u8>` becomes bytes, never an array of numbers. Generated types implement this trait; so
/// does every type a generated type contains.
pub trait Encode {
    /// The Convex value for `self`.
    fn encode(&self) -> Value;
}

/// Converts a Convex value into a Rust value, rejecting values the type does not allow.
///
/// Decoding never coerces between wire kinds: a Float64 is not an Int64 even when it is whole, and
/// a string is not bytes.
///
/// ```
/// use rust_convex::{Decode, Value};
///
/// assert_eq!(i64::decode(Value::Int64(7))?, 7);
/// assert!(i64::decode(Value::Float64(7.0)).is_err());
/// assert_eq!(Option::<String>::decode(Value::Null)?, None);
/// # Ok::<(), rust_convex::DecodeError>(())
/// ```
pub trait Decode: Sized {
    /// Decodes `value`, consuming it.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] locating the first part of `value` this type does not allow.
    fn decode(value: Value) -> Result<Self, DecodeError>;
}

/// A type that can key a Convex record, which is an object with dynamic keys.
///
/// Implemented by `String`, by [`Id`](crate::Id), and by generated enums of string literals.
pub trait ObjectKey: Ord + Sized {
    /// The exact object key for `self`.
    fn as_key(&self) -> &str;

    /// Reads a key from a record.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] when the key is not one this type allows.
    fn from_key(key: String) -> Result<Self, DecodeError>;
}

impl Encode for Value {
    fn encode(&self) -> Value {
        self.clone()
    }
}

impl Decode for Value {
    /// Accepts every value.
    fn decode(value: Value) -> Result<Self, DecodeError> {
        Ok(value)
    }
}

/// `()` stands for Convex `null`, including the result of a function that returns nothing.
impl Encode for () {
    fn encode(&self) -> Value {
        Value::Null
    }
}

impl Decode for () {
    /// Accepts only `null`.
    fn decode(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Null => Ok(()),
            other => Err(DecodeError::unexpected("null", &other)),
        }
    }
}

impl Encode for bool {
    fn encode(&self) -> Value {
        Value::Boolean(*self)
    }
}

impl Decode for bool {
    fn decode(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Boolean(flag) => Ok(flag),
            other => Err(DecodeError::unexpected("boolean", &other)),
        }
    }
}

impl Encode for i64 {
    fn encode(&self) -> Value {
        Value::Int64(*self)
    }
}

impl Decode for i64 {
    /// Accepts only Int64 values; a whole Float64 is still a Float64.
    fn decode(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Int64(number) => Ok(number),
            other => Err(DecodeError::unexpected("int64", &other)),
        }
    }
}

impl Encode for f64 {
    fn encode(&self) -> Value {
        Value::Float64(*self)
    }
}

impl Decode for f64 {
    /// Accepts only Float64 values; an Int64 is still an Int64.
    fn decode(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Float64(number) => Ok(number),
            other => Err(DecodeError::unexpected("float64", &other)),
        }
    }
}

impl Encode for str {
    fn encode(&self) -> Value {
        Value::String(self.to_owned())
    }
}

impl Encode for String {
    fn encode(&self) -> Value {
        Value::String(self.clone())
    }
}

impl Decode for String {
    fn decode(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::String(text) => Ok(text),
            other => Err(DecodeError::unexpected("string", &other)),
        }
    }
}

/// A `Vec<u8>` is a Convex byte string. Convex has no 8-bit integer, so no other vector of bytes
/// is meaningful.
impl Encode for Vec<u8> {
    fn encode(&self) -> Value {
        Value::Bytes(self.clone())
    }
}

impl Decode for Vec<u8> {
    fn decode(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Bytes(bytes) => Ok(bytes),
            other => Err(DecodeError::unexpected("bytes", &other)),
        }
    }
}

/// `None` is `null`. In an object, whether `None` sends `null` or leaves the key out is decided
/// by the field's presence; see [`ObjectEncoder`](crate::ObjectEncoder).
impl<T: Encode> Encode for Option<T> {
    fn encode(&self) -> Value {
        match self {
            Some(value) => value.encode(),
            None => Value::Null,
        }
    }
}

impl<T: Decode> Decode for Option<T> {
    /// `null` is `None`; anything else must decode as `T`.
    fn decode(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Null => Ok(None),
            other => T::decode(other).map(Some),
        }
    }
}

/// A `Vec<T>` is a Convex array, except `Vec<u8>`, which is bytes.
impl<T: Encode> Encode for Vec<T> {
    fn encode(&self) -> Value {
        Value::Array(self.iter().map(Encode::encode).collect())
    }
}

impl<T: Decode> Decode for Vec<T> {
    fn decode(value: Value) -> Result<Self, DecodeError> {
        let Value::Array(elements) = value else {
            return Err(DecodeError::unexpected("array", &value));
        };
        elements
            .into_iter()
            .enumerate()
            .map(|(index, element)| T::decode(element).map_err(|error| error.at_index(index)))
            .collect()
    }
}

/// A `BTreeMap` is a Convex record: an object whose keys are data.
impl<K: ObjectKey, V: Encode> Encode for BTreeMap<K, V> {
    fn encode(&self) -> Value {
        Value::Object(
            self.iter().map(|(key, value)| (key.as_key().to_owned(), value.encode())).collect(),
        )
    }
}

impl<K: ObjectKey, V: Decode> Decode for BTreeMap<K, V> {
    fn decode(value: Value) -> Result<Self, DecodeError> {
        let Value::Object(fields) = value else {
            return Err(DecodeError::unexpected("object", &value));
        };
        let mut record = BTreeMap::new();
        for (key, value) in fields {
            let decoded = V::decode(value).map_err(|error| error.at_key(&key))?;
            let error_key = key.clone();
            let key = K::from_key(key).map_err(|error| error.at_key(&error_key))?;
            record.insert(key, decoded);
        }
        Ok(record)
    }
}

impl ObjectKey for String {
    fn as_key(&self) -> &str {
        self
    }

    /// Accepts every key.
    fn from_key(key: String) -> Result<Self, DecodeError> {
        Ok(key)
    }
}

/// Implements `Encode` and `Decode` for a tuple, which Convex represents as a fixed-length array.
macro_rules! tuple_codec {
    ($length:literal; $($name:ident $element:ident $index:tt),+) => {
        impl<$($name: Encode),+> Encode for ($($name,)+) {
            fn encode(&self) -> Value {
                Value::Array(vec![$(self.$index.encode()),+])
            }
        }

        impl<$($name: Decode),+> Decode for ($($name,)+) {
            /// Accepts only an array of exactly the tuple's length.
            fn decode(value: Value) -> Result<Self, DecodeError> {
                let Value::Array(elements) = value else {
                    return Err(DecodeError::unexpected(
                        concat!("an array of ", stringify!($length), " elements"),
                        &value,
                    ));
                };
                let [$($element),+] = <[Value; $length]>::try_from(elements).map_err(|elements| {
                    DecodeError::wrong_length($length, elements.len())
                })?;
                Ok(($($name::decode($element).map_err(|error| error.at_index($index))?,)+))
            }
        }
    };
}

tuple_codec!(1; A a 0);
tuple_codec!(2; A a 0, B b 1);
tuple_codec!(3; A a 0, B b 1, C c 2);
tuple_codec!(4; A a 0, B b 1, C c 2, D d 3);
tuple_codec!(5; A a 0, B b 1, C c 2, D d 3, E e 4);
tuple_codec!(6; A a 0, B b 1, C c 2, D d 3, E e 4, F f 5);
tuple_codec!(7; A a 0, B b 1, C c 2, D d 3, E e 4, F f 5, G g 6);
tuple_codec!(8; A a 0, B b 1, C c 2, D d 3, E e 4, F f 5, G g 6, H h 7);
tuple_codec!(9; A a 0, B b 1, C c 2, D d 3, E e 4, F f 5, G g 6, H h 7, I i 8);
tuple_codec!(10; A a 0, B b 1, C c 2, D d 3, E e 4, F f 5, G g 6, H h 7, I i 8, J j 9);
tuple_codec!(11; A a 0, B b 1, C c 2, D d 3, E e 4, F f 5, G g 6, H h 7, I i 8, J j 9, K k 10);
tuple_codec!(12; A a 0, B b 1, C c 2, D d 3, E e 4, F f 5, G g 6, H h 7, I i 8, J j 9, K k 10, L l 11);
