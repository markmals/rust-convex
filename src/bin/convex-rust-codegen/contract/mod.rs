//! The neutral Convex contract, format version 1, as validated data.
//!
//! A [`Contract`] only exists after [`read`] has checked the whole document: every reference
//! resolves, every ID names a table, no named type is recursive, and table documents carry their
//! system fields. Later stages rely on those facts instead of rechecking them.

pub(crate) mod diagnostic;
pub(crate) mod path;
mod reader;
mod validate;

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};

pub(crate) use reader::read;

/// A validated contract.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Contract {
    pub(crate) provenance: Provenance,
    /// Sorted by Convex path.
    pub(crate) functions: Vec<Function>,
    /// Sorted by name.
    pub(crate) tables: Vec<Table>,
    pub(crate) types: BTreeMap<String, Shape>,
}

impl Contract {
    /// Follows `ref` shapes until reaching one that is not a reference.
    ///
    /// Validation guarantees references resolve and are acyclic.
    pub(crate) fn resolve<'a>(&'a self, mut shape: &'a Shape) -> &'a Shape {
        while let Shape::Ref { name } = shape {
            match self.types.get(name) {
                Some(target) => shape = target,
                None => break,
            }
        }
        shape
    }
}

/// The tools and inputs that produced a contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Provenance {
    pub(crate) exporter_version: String,
    pub(crate) convex_version: String,
    pub(crate) typescript_version: String,
    /// A 64-digit hexadecimal SHA-256 digest.
    pub(crate) source_hash: String,
}

/// A public, client-callable Convex function.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Function {
    /// The exact Convex address, such as `events:list` or `admin/stats` (a default export).
    pub(crate) path: String,
    /// Module path segments, such as `["admin", "users"]`.
    pub(crate) module: Vec<String>,
    /// The backend export name.
    pub(crate) name: String,
    pub(crate) kind: FunctionKind,
    pub(crate) arguments: ObjectShape,
    pub(crate) result: Shape,
    pub(crate) type_source: TypeSource,
    pub(crate) source: Option<SourceLocation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FunctionKind {
    Query,
    Mutation,
    Action,
}

/// How the exporter determined a function's types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeSource {
    Inferred,
    Validator,
    Dynamic,
}

/// A repository-relative backend source location.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SourceLocation {
    pub(crate) file: String,
    /// One-based.
    pub(crate) line: u64,
}

impl fmt::Display for SourceLocation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.file, self.line)
    }
}

/// Why Convex would reject `name` as an object field name, if it would.
///
/// These are the rules the official JavaScript client applies to every object key: no leading
/// `$`, which marks envelopes; printable ASCII only; at most 1024 characters. The library's codec
/// enforces the same rules, so a contract field outside them could never be sent or received.
pub(crate) fn field_name_problem(name: &str) -> Option<&'static str> {
    const MAX_LENGTH: usize = 1024;
    if name.starts_with('$') {
        Some("it begins with `$`, which Convex reserves")
    } else if !name.bytes().all(|byte| (0x20..0x7f).contains(&byte)) {
        Some("it contains a character other than printable ASCII")
    } else if name.len() > MAX_LENGTH {
        Some("it is longer than 1024 characters")
    } else {
        None
    }
}

/// A backend table.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Table {
    pub(crate) name: String,
    pub(crate) document: Shape,
}

/// A Convex value shape. Optionality belongs to [`FieldShape`]; nullability is a union containing
/// [`Shape::Null`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Shape {
    String,
    Boolean,
    Float64,
    Int64 {
        semantic: Option<Int64Semantic>,
    },
    Bytes,
    Null,
    /// An explicitly opted-in position that carries any Convex value.
    Dynamic,
    Id {
        table: String,
    },
    Array {
        element: Box<Shape>,
    },
    Object(ObjectShape),
    Record {
        key: Box<Shape>,
        value: Box<Shape>,
    },
    Union {
        variants: Vec<Shape>,
    },
    Literal(Literal),
    Tuple {
        elements: Vec<Shape>,
    },
    Ref {
        name: String,
    },
}

/// A client-boundary meaning attached to an Int64 shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Int64Semantic {
    /// A commit timestamp in nanoseconds, resolved by the backend at commit time.
    CommitTimestamp,
}

/// The fields of an object shape.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ObjectShape {
    /// Sorted by wire name, with unique names.
    pub(crate) fields: Vec<FieldShape>,
}

/// One property of an object shape.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FieldShape {
    /// The exact wire key.
    pub(crate) name: String,
    pub(crate) shape: Shape,
    /// Whether the key may be absent, independently of whether its value may be `null`.
    pub(crate) optional: bool,
}

/// The value of a literal shape.
///
/// Float64 literals are finite. They compare and hash by value with negative zero equal to zero,
/// which is how the wire tells them apart: `-0` and `0` are the same JSON number.
#[derive(Debug, Clone)]
pub(crate) enum Literal {
    String(String),
    Boolean(bool),
    Float64(f64),
    Int64(i64),
}

impl Literal {
    fn rank(&self) -> u8 {
        match self {
            Literal::String(_) => 0,
            Literal::Boolean(_) => 1,
            Literal::Float64(_) => 2,
            Literal::Int64(_) => 3,
        }
    }
}

/// Bits of a finite float with negative zero folded into zero.
fn float_key(number: f64) -> u64 {
    if number == 0.0 { 0 } else { number.to_bits() }
}

impl PartialEq for Literal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Literal {}

impl Hash for Literal {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.rank().hash(state);
        match self {
            Literal::String(text) => text.hash(state),
            Literal::Boolean(flag) => flag.hash(state),
            Literal::Float64(number) => float_key(*number).hash(state),
            Literal::Int64(number) => number.hash(state),
        }
    }
}

impl PartialOrd for Literal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Literal {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Literal::String(left), Literal::String(right)) => left.cmp(right),
            (Literal::Boolean(left), Literal::Boolean(right)) => left.cmp(right),
            (Literal::Float64(left), Literal::Float64(right)) => {
                if float_key(*left) == float_key(*right) {
                    Ordering::Equal
                } else {
                    left.total_cmp(right)
                }
            }
            (Literal::Int64(left), Literal::Int64(right)) => left.cmp(right),
            _ => self.rank().cmp(&other.rank()),
        }
    }
}
