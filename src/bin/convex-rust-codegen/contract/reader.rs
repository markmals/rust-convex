use std::collections::{BTreeMap, BTreeSet};

use super::diagnostic::{self, Code, Diagnostic};
use super::path::ContractPath;
use super::{Contract, Function, Provenance, Shape, SourceLocation, Table, validate};
use crate::json::{self, JsonValue, Number};

mod checks;
mod function;
mod shape;
#[cfg(test)]
pub(super) mod test_support;
#[cfg(test)]
mod tests;

const DOCUMENT_KEYS: &[&str] = &["formatVersion", "functions", "provenance", "tables", "types"];
const PROVENANCE_KEYS: &[&str] =
    &["convexVersion", "exporterVersion", "sourceHash", "typescriptVersion"];
const TABLE_KEYS: &[&str] = &["document", "name"];

/// Parses and validates a format version 1 contract, collecting every problem it finds.
///
/// Returns the diagnostics sorted with [`super::diagnostic::sort`]. An unsupported or missing
/// format version is reported alone, before anything else is read.
pub(crate) fn read(bytes: &[u8]) -> Result<Contract, Vec<Diagnostic>> {
    let root = json::parse(bytes).map_err(|diagnostic| vec![diagnostic])?;
    check_format_version(&root).map_err(|diagnostic| vec![diagnostic])?;
    let mut reader = Reader::default();
    let Document { provenance, mut functions, mut tables, types } = reader.read_document(&root);
    let mut diagnostics = reader.diagnostics;
    diagnostics.extend(validate::validate(&functions, &tables, &types));
    match provenance {
        Some(provenance) if diagnostics.is_empty() => {
            functions.sort_by(|left, right| left.path.cmp(&right.path));
            tables.sort_by(|left, right| left.name.cmp(&right.name));
            Ok(Contract { provenance, functions, tables, types })
        }
        _ => {
            diagnostic::sort(&mut diagnostics);
            Err(diagnostics)
        }
    }
}

/// Requires an object root whose `formatVersion` is exactly the integer 1.
fn check_format_version(root: &JsonValue) -> Result<(), Diagnostic> {
    if !matches!(root, JsonValue::Object(_)) {
        let message =
            format!("Expected the contract to be an object, found {}.", root.kind_description());
        return Err(Diagnostic::contract(Code::InvalidValue, message, None));
    }
    match root.member("formatVersion") {
        Some(JsonValue::Number(Number::Unsigned(1))) => Ok(()),
        Some(_) => Err(Diagnostic::contract(
            Code::UnsupportedFormatVersion,
            "Unsupported contract format version; this generator reads format version 1.",
            Some(ContractPath::root().member("formatVersion")),
        )),
        None => Err(Diagnostic::contract(
            Code::UnsupportedFormatVersion,
            "The contract has no `formatVersion`; this generator reads format version 1.",
            None,
        )),
    }
}

/// The declarations that read without problems; validation checks how they fit together.
#[derive(Default)]
struct Document {
    provenance: Option<Provenance>,
    functions: Vec<Function>,
    tables: Vec<Table>,
    types: BTreeMap<String, Shape>,
}

#[derive(Default)]
struct Reader {
    diagnostics: Vec<Diagnostic>,
    /// The backend source of the function being read, attributed to every diagnostic in it.
    source: Option<SourceLocation>,
}

impl Reader {
    fn read_document(&mut self, root: &JsonValue) -> Document {
        let root_path = ContractPath::root();
        let Some(members) = self.object_members(root, &root_path, DOCUMENT_KEYS, DOCUMENT_KEYS)
        else {
            return Document::default();
        };
        Document {
            provenance: members.get("provenance").and_then(|node| self.read_provenance(node)),
            types: members.get("types").map(|node| self.read_types(node)).unwrap_or_default(),
            tables: members.get("tables").map(|node| self.read_tables(node)).unwrap_or_default(),
            functions: members
                .get("functions")
                .map(|node| self.read_functions(node))
                .unwrap_or_default(),
        }
    }

    fn read_provenance(&mut self, node: &JsonValue) -> Option<Provenance> {
        let path = ContractPath::root().member("provenance");
        let members = self.object_members(node, &path, PROVENANCE_KEYS, PROVENANCE_KEYS)?;
        let mut string = |key: &'static str| {
            members.get(key).and_then(|node| self.non_empty_string(node, path.member(key)))
        };
        let exporter_version = string("exporterVersion");
        let convex_version = string("convexVersion");
        let typescript_version = string("typescriptVersion");
        let mut source_hash = string("sourceHash");
        let is_digest =
            |hash: &str| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit());
        if source_hash.as_deref().is_some_and(|hash| !is_digest(hash)) {
            let message = "Expected a SHA-256 hexadecimal digest.";
            self.report(Code::InvalidValue, message, path.member("sourceHash"));
            source_hash = None;
        }
        Some(Provenance {
            exporter_version: exporter_version?,
            convex_version: convex_version?,
            typescript_version: typescript_version?,
            source_hash: source_hash?,
        })
    }

    fn read_types(&mut self, node: &JsonValue) -> BTreeMap<String, Shape> {
        let JsonValue::Object(members) = node else {
            self.report_kind_mismatch("`types` to be an object", node, "types");
            return BTreeMap::new();
        };
        let mut types = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for (name, value) in members {
            let path = ContractPath::named_type(name);
            if !seen.insert(name.as_str()) {
                self.report(Code::DuplicateType, "The named type is defined more than once.", path);
                continue;
            }
            if name.is_empty() {
                let message = "Named type names must not be empty.";
                self.report(Code::InvalidValue, message, path.clone());
            }
            if let Some(shape) = self.read_shape(value, &path) {
                types.insert(name.clone(), shape);
            }
        }
        types
    }

    fn read_tables(&mut self, node: &JsonValue) -> Vec<Table> {
        let JsonValue::Array(elements) = node else {
            self.report_kind_mismatch("`tables` to be an array", node, "tables");
            return Vec::new();
        };
        let mut tables = Vec::with_capacity(elements.len());
        for (index, element) in elements.iter().enumerate() {
            let path = element.member("name").and_then(JsonValue::as_str).map_or_else(
                || ContractPath::root().member("tables").index(index),
                ContractPath::table,
            );
            let Some(members) = self.object_members(element, &path, TABLE_KEYS, TABLE_KEYS) else {
                continue;
            };
            let name = members
                .get("name")
                .and_then(|node| self.non_empty_string(node, path.member("name")));
            let document = members
                .get("document")
                .and_then(|node| self.read_shape(node, &path.member("document")));
            if let (Some(name), Some(document)) = (name, document) {
                tables.push(Table { name, document });
            }
        }
        tables
    }
}
