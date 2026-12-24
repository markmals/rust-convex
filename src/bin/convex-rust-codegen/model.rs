//! The Rust declarations generated from a contract, before they are rendered as text.

use std::collections::BTreeMap;

use crate::contract::{FunctionKind, Literal, Provenance};

/// The path of a generated item from the generated module's root: module segments, then the
/// item's name. Segments are written as they appear in source, raw identifiers included.
pub(crate) type ItemPath = Vec<String>;

/// A Rust type in generated code.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RustType {
    String,
    Bool,
    F64,
    I64,
    /// `Vec<u8>`, a Convex byte string.
    Bytes,
    /// `()`, Convex `null`.
    Unit,
    /// `rust_convex::Value`, an explicitly dynamic position.
    Value,
    /// `rust_convex::Id` branded by the table marker at this path.
    Id(ItemPath),
    Vec(Box<RustType>),
    Map {
        key: Box<RustType>,
        value: Box<RustType>,
    },
    Tuple(Vec<RustType>),
    Option(Box<RustType>),
    /// `rust_convex::Field`, for optional nullable fields.
    Field(Box<RustType>),
    Named(ItemPath),
}

/// The generated module.
#[derive(Debug)]
pub(crate) struct GeneratedModule {
    pub(crate) provenance: Provenance,
    pub(crate) root: Module,
}

/// A generated module: its items and its submodules, each in name order when rendered.
#[derive(Debug, Default)]
pub(crate) struct Module {
    pub(crate) documentation: Vec<String>,
    pub(crate) items: BTreeMap<String, Item>,
    pub(crate) modules: BTreeMap<String, Module>,
}

/// A declaration with its documentation, one line per element.
#[derive(Debug)]
pub(crate) struct Item {
    pub(crate) documentation: Vec<String>,
    pub(crate) kind: ItemKind,
}

#[derive(Debug)]
pub(crate) enum ItemKind {
    /// An uninhabited table marker implementing `rust_convex::Table`.
    Table {
        wire_name: String,
    },
    Struct {
        fields: Vec<StructField>,
        request: Option<RequestInfo>,
    },
    Enum(EnumDeclaration),
    Alias(RustType),
}

/// What makes a struct a request.
#[derive(Debug)]
pub(crate) struct RequestInfo {
    pub(crate) kind: FunctionKind,
    pub(crate) function_path: String,
    pub(crate) output: ItemPath,
}

#[derive(Debug)]
pub(crate) struct StructField {
    /// The Rust identifier, unescaped.
    pub(crate) name: String,
    pub(crate) wire_name: String,
    /// The field's declared type, including the `Option` or `Field` its presence adds.
    pub(crate) declared: RustType,
    pub(crate) presence: Presence,
    pub(crate) documentation: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    Required,
    /// May be absent; never `null`.
    Optional,
    /// May be absent or `null`.
    OptionalNullable,
}

#[derive(Debug)]
pub(crate) struct EnumDeclaration {
    pub(crate) variants: Vec<Variant>,
    /// How decoding chooses a variant, one branch per wire kind the enum accepts.
    pub(crate) branches: Vec<KindBranch>,
    /// Whether the enum keys a record, so it implements `rust_convex::ObjectKey`.
    pub(crate) record_key: bool,
}

impl EnumDeclaration {
    /// Whether every variant is a literal, so the enum is fieldless.
    pub(crate) fn is_fieldless(&self) -> bool {
        self.variants.iter().all(|variant| variant.literal.is_some())
    }
}

#[derive(Debug)]
pub(crate) struct Variant {
    pub(crate) name: String,
    pub(crate) documentation: Vec<String>,
    /// The literal a fieldless variant stands for.
    pub(crate) literal: Option<Literal>,
    /// The type a data-carrying variant holds.
    pub(crate) payload: Option<RustType>,
}

/// The wire kinds a union can be told apart by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum WireKind {
    Boolean,
    String,
    Float64,
    Int64,
    Bytes,
    Array,
    Object,
}

#[derive(Debug)]
pub(crate) struct KindBranch {
    pub(crate) kind: WireKind,
    pub(crate) matcher: Matcher,
}

/// How the values of one wire kind map to variants.
#[derive(Debug)]
pub(crate) enum Matcher {
    /// Every value of the kind belongs to this variant.
    Single(String),
    /// Values are matched by literal.
    Values(Vec<ValueBranch>),
    /// Objects are matched by the literal value of one field.
    Discriminant { field: String, branches: Vec<ValueBranch> },
}

#[derive(Debug)]
pub(crate) struct ValueBranch {
    pub(crate) values: Vec<Literal>,
    pub(crate) variant: String,
    /// Whether the matched value is decoded as the variant's payload, rather than the variant
    /// being a fieldless literal.
    pub(crate) decodes_payload: bool,
}
