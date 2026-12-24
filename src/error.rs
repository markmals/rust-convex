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
/// message never includes a value, which may be user data, though its path names object keys,
/// and a record's keys are data.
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
/// The only such value is an object with a key Convex does not accept as a field name: one
/// beginning with `$`, which Convex reserves for envelopes such as `$integer`, one containing a
/// character other than printable ASCII, or one longer than 1024 characters. These are the rules
/// the official JavaScript client enforces. Nothing is sent when encoding fails.
///
/// The key and where it is may be user data, so neither the message nor the `Debug` output shows
/// them; code that needs them reads [`EncodeError::key`] and [`EncodeError::path`].
#[derive(Clone, PartialEq, Eq)]
pub struct EncodeError {
    reversed_path: Vec<PathSegment>,
    key: String,
    problem: KeyProblem,
}

/// Why Convex rejects an object key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyProblem {
    ReservedPrefix,
    InvalidCharacter,
    TooLong,
}

impl KeyProblem {
    /// The longest field name Convex accepts.
    pub(crate) const MAX_LENGTH: usize = 1024;

    /// What is wrong with `key` as a Convex field name, if anything.
    pub(crate) fn of(key: &str) -> Option<Self> {
        if key.starts_with('$') {
            Some(Self::ReservedPrefix)
        } else if !key.bytes().all(|byte| (0x20..0x7f).contains(&byte)) {
            Some(Self::InvalidCharacter)
        } else if key.len() > Self::MAX_LENGTH {
            Some(Self::TooLong)
        } else {
            None
        }
    }

    /// The problem as the end of a sentence about the key.
    pub(crate) fn describe(self) -> &'static str {
        match self {
            Self::ReservedPrefix => "begins with `$`, which Convex reserves",
            Self::InvalidCharacter => "contains a character other than printable ASCII",
            Self::TooLong => "is longer than the 1024 characters Convex allows",
        }
    }
}

impl EncodeError {
    pub(crate) fn invalid_key(key: &str, problem: KeyProblem) -> Self {
        Self { reversed_path: Vec::new(), key: key.to_owned(), problem }
    }

    pub(crate) fn at_segment(mut self, segment: PathSegment) -> Self {
        self.reversed_path.push(segment);
        self
    }

    /// The path of the object holding the invalid key, from the outermost value inward.
    #[must_use]
    pub fn path(&self) -> Vec<PathSegment> {
        self.reversed_path.iter().rev().cloned().collect()
    }

    /// The invalid key.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }
}

impl fmt::Debug for EncodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EncodeError")
            .field("problem", &self.problem)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for EncodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "an object key {}", self.problem.describe())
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
