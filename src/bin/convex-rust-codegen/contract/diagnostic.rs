use std::fmt;

use super::SourceLocation;
use super::path::ContractPath;

/// A problem found while reading inputs or generating code from them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    pub(crate) code: Code,
    /// A human-readable explanation, including the fix when one is known.
    pub(crate) message: String,
    /// The contract path of the affected declaration or shape, when there is one.
    pub(crate) path: Option<ContractPath>,
    pub(crate) file: InputFile,
    /// The backend source of the function involved, when the contract records one.
    pub(crate) source: Option<SourceLocation>,
}

/// The input file a diagnostic refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum InputFile {
    Configuration,
    Contract,
}

/// A stable identifier for the kind of problem, independent of message wording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Code {
    // Reading the contract.
    /// The document is not well-formed JSON.
    Syntax,
    /// `formatVersion` is missing or not 1.
    UnsupportedFormatVersion,
    /// An object has a member the format does not define.
    UnexpectedKey,
    /// An object lacks a required member.
    MissingKey,
    /// A JSON object repeats a member name.
    DuplicateKey,
    /// A member has the wrong JSON type or an invalid value.
    InvalidValue,
    /// A shape uses a `kind` the format does not define.
    UnknownShapeKind,
    /// A `ref` names a type that `types` does not define.
    DanglingReference,
    /// An `id` names a table that `tables` does not define.
    UnknownTable,
    /// Two functions share a Convex path.
    DuplicateFunction,
    /// Two tables share a name.
    DuplicateTable,
    /// Two named types share a name.
    DuplicateType,
    /// An object shape repeats a field name.
    DuplicateField,
    /// Named types refer to each other in a cycle.
    RecursiveReference,
    /// A literal is not a string, boolean, finite number, or canonical Int64 envelope.
    InvalidLiteral,
    /// A record key is not a string, ID, string literal, or a union of those.
    InvalidRecordKey,
    /// A union has no variants.
    EmptyUnion,
    // Generating Rust.
    /// Union variants overlap on the wire, so decoding would have to guess.
    OverlappingUnion,
    /// A tuple has no elements or more than Rust's codec supports.
    UnsupportedTuple,
    /// Two generated Rust names collide, or a name is reserved.
    NameCollision,
    /// No Rust identifier can be derived from a backend name.
    Unnameable,
    /// A `[names]` override is not a usable Rust identifier.
    InvalidName,
    /// A `[names]` override matches no generated declaration.
    UnusedNameOverride,
    // Inputs.
    /// The configuration is malformed.
    InvalidConfiguration,
    /// An input file could not be read.
    UnreadableFile,
}

impl Diagnostic {
    /// A diagnostic about the contract.
    pub(crate) fn contract(
        code: Code,
        message: impl Into<String>,
        path: Option<ContractPath>,
    ) -> Self {
        Self { code, message: message.into(), path, file: InputFile::Contract, source: None }
    }

    /// A diagnostic about the configuration.
    pub(crate) fn configuration(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            path: None,
            file: InputFile::Configuration,
            source: None,
        }
    }

    /// The same diagnostic, attributed to a backend source location.
    pub(crate) fn with_source(mut self, source: Option<SourceLocation>) -> Self {
        self.source = source;
        self
    }
}

impl fmt::Display for Diagnostic {
    /// `<path>: <message> (defined at <source>)`, omitting the parts that are absent.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(path) = &self.path {
            write!(formatter, "{path}: ")?;
        }
        formatter.write_str(&self.message)?;
        if let Some(source) = &self.source {
            write!(formatter, " (defined at {source})")?;
        }
        Ok(())
    }
}

/// Orders diagnostics by file (configuration first), path, code, and message, so reports are
/// reproducible.
pub(crate) fn sort(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(|left, right| {
        left.file
            .cmp(&right.file)
            .then_with(|| {
                let left_path = left.path.as_ref().map(ToString::to_string).unwrap_or_default();
                let right_path = right.path.as_ref().map(ToString::to_string).unwrap_or_default();
                left_path.cmp(&right_path)
            })
            .then_with(|| left.code.cmp(&right.code))
            .then_with(|| left.message.cmp(&right.message))
    });
}
