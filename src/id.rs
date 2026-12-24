use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use crate::codec::{Decode, Encode, ObjectKey};
use crate::error::DecodeError;
use crate::value::Value;

/// A Convex table, used to brand [`Id`]s.
///
/// Generated code declares one uninhabited type per table and implements this trait for it.
pub trait Table {
    /// The table's exact backend name, such as `trips` or `_storage`.
    const NAME: &'static str;
}

/// The ID of a document in table `T`.
///
/// On the wire an ID is a string; in Rust, IDs of different tables are different types, so an
/// event's ID cannot be passed where a trip's ID is expected. A typed ID proves nothing about the
/// document: it may have been deleted, and the caller may not be allowed to read it.
///
/// ```
/// use rust_convex::{Id, Table};
///
/// enum Trips {}
/// impl Table for Trips {
///     const NAME: &'static str = "trips";
/// }
///
/// let id = Id::<Trips>::new_unchecked("k57d3b2x9mq8f1yz");
/// assert_eq!(id.as_str(), "k57d3b2x9mq8f1yz");
/// assert_eq!(format!("{id:?}"), r#"Id<trips>("k57d3b2x9mq8f1yz")"#);
/// ```
pub struct Id<T> {
    raw: String,
    table: PhantomData<fn() -> T>,
}

impl<T: Table> Id<T> {
    /// Brands a stored ID string as belonging to table `T`.
    ///
    /// Nothing is checked: the string may not be an ID, or may belong to another table. IDs
    /// decoded from a backend result are already typed; use this only for IDs the program stored
    /// itself, such as a command-line argument.
    #[must_use]
    pub fn new_unchecked(raw: impl Into<String>) -> Self {
        Self { raw: raw.into(), table: PhantomData }
    }

    /// The ID string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// The ID string, consuming the ID.
    #[must_use]
    pub fn into_string(self) -> String {
        self.raw
    }
}

// Implemented by hand: derives would require `T` itself to implement each trait.
impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        Self { raw: self.raw.clone(), table: PhantomData }
    }
}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T> Eq for Id<T> {}

impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<T: Table> fmt::Debug for Id<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Id<{}>({:?})", T::NAME, self.raw)
    }
}

impl<T> fmt::Display for Id<T> {
    /// The ID string.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.raw)
    }
}

impl<T> AsRef<str> for Id<T> {
    fn as_ref(&self) -> &str {
        &self.raw
    }
}

impl<T: Table> Encode for Id<T> {
    fn encode(&self) -> Value {
        Value::String(self.raw.clone())
    }
}

impl<T: Table> Decode for Id<T> {
    /// Accepts any string; the table is the contract's promise, not something the wire proves.
    fn decode(value: Value) -> Result<Self, DecodeError> {
        String::decode(value).map(Self::new_unchecked)
    }
}

impl<T: Table> ObjectKey for Id<T> {
    fn as_key(&self) -> &str {
        &self.raw
    }

    fn from_key(key: String) -> Result<Self, DecodeError> {
        Ok(Self::new_unchecked(key))
    }
}
