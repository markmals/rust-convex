use std::error::Error;
use std::fmt;

use crate::value::{Value, ValueKind};

/// One step into a value: an object key or an array position.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PathSegment {
    /// An object field or record key, by its exact wire name.
    Key(String),
    /// A position in an array or tuple.
    Index(usize),
}

/// A wire value that does not match the type decoding it.
///
/// The error records where the mismatch is, as a path from the outermost value, and why. Its
/// message never includes the offending value, which may be user data.
///
/// ```
/// use rust_convex::{Decode, PathSegment, Value};
///
/// let error = Vec::<String>::decode(Value::from_json(r#"["a", 2]"#)?).unwrap_err();
/// assert_eq!(error.path(), [PathSegment::Index(1)]);
/// assert_eq!(error.to_string(), "expected string, found float64 at `[1]`");
/// # Ok::<(), rust_convex::DecodeError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    /// Innermost segment first, so wrapping an error while it propagates outward is a push.
    reversed_path: Vec<PathSegment>,
    reason: DecodeReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DecodeReason {
    Unexpected { expected: &'static str, found: ValueKind },
    WrongLength { expected: usize, found: usize },
    MissingField,
    Syntax(String),
}

impl DecodeError {
    /// A value of the wrong kind, or a value its type does not allow, such as an unknown literal.
    ///
    /// `expected` describes what was allowed, for example `string` or `"draft" or "published"`.
    #[must_use]
    pub fn unexpected(expected: &'static str, found: &Value) -> Self {
        Self::new(DecodeReason::Unexpected { expected, found: found.kind() })
    }

    /// A required object field that is absent.
    #[must_use]
    pub fn missing_field(key: &str) -> Self {
        Self::new(DecodeReason::MissingField).at_key(key)
    }

    /// An array whose length differs from a tuple's.
    pub(crate) fn wrong_length(expected: usize, found: usize) -> Self {
        Self::new(DecodeReason::WrongLength { expected, found })
    }

    /// Text that is not Convex-encoded JSON, such as invalid JSON, an unknown `$` envelope, or
    /// an envelope with invalid contents.
    pub(crate) fn syntax(message: impl Into<String>) -> Self {
        Self::new(DecodeReason::Syntax(message.into()))
    }

    fn new(reason: DecodeReason) -> Self {
        Self { reversed_path: Vec::new(), reason }
    }

    /// Places this error inside the object field `key`.
    #[must_use]
    pub fn at_key(mut self, key: &str) -> Self {
        self.reversed_path.push(PathSegment::Key(key.to_owned()));
        self
    }

    /// Places this error at position `index` of an array or tuple.
    #[must_use]
    pub fn at_index(mut self, index: usize) -> Self {
        self.reversed_path.push(PathSegment::Index(index));
        self
    }

    /// Where the mismatch is, from the outermost value inward. Empty for the outermost value.
    #[must_use]
    pub fn path(&self) -> Vec<PathSegment> {
        self.reversed_path.iter().rev().cloned().collect()
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.reason {
            DecodeReason::Unexpected { expected, found } => {
                write!(formatter, "expected {expected}, found {found}")?;
            }
            DecodeReason::WrongLength { expected, found } => {
                write!(formatter, "expected an array of {expected} elements, found {found}")?;
            }
            DecodeReason::MissingField => formatter.write_str("missing required field")?,
            DecodeReason::Syntax(message) => formatter.write_str(message)?,
        }
        if !self.reversed_path.is_empty() {
            write!(formatter, " at `{}`", RenderedPath(&self.reversed_path))?;
        }
        Ok(())
    }
}

impl Error for DecodeError {}

/// A value that cannot be written as Convex-encoded JSON.
///
/// The only such value is an object with a key beginning with `$`, which Convex reserves for
/// envelopes such as `$integer`. Nothing is sent when encoding fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodeError {
    reversed_path: Vec<PathSegment>,
    key: String,
}

impl EncodeError {
    pub(crate) fn reserved_key(key: &str) -> Self {
        Self { reversed_path: Vec::new(), key: key.to_owned() }
    }

    pub(crate) fn at_segment(mut self, segment: PathSegment) -> Self {
        self.reversed_path.push(segment);
        self
    }

    /// The path of the object holding the reserved key, from the outermost value inward.
    #[must_use]
    pub fn path(&self) -> Vec<PathSegment> {
        self.reversed_path.iter().rev().cloned().collect()
    }

    /// The reserved key.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }
}

impl fmt::Display for EncodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "object key `{}` begins with `$`, which Convex reserves", self.key)?;
        if !self.reversed_path.is_empty() {
            write!(formatter, " at `{}`", RenderedPath(&self.reversed_path))?;
        }
        Ok(())
    }
}

impl Error for EncodeError {}

/// Renders a reversed path as `field.nested[2].leaf`.
struct RenderedPath<'a>(&'a [PathSegment]);

impl fmt::Display for RenderedPath<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (position, segment) in self.0.iter().rev().enumerate() {
            match segment {
                PathSegment::Key(key) if position == 0 => formatter.write_str(key)?,
                PathSegment::Key(key) => write!(formatter, ".{key}")?,
                PathSegment::Index(index) => write!(formatter, "[{index}]")?,
            }
        }
        Ok(())
    }
}
