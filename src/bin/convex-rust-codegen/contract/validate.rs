//! Semantic checks that need the whole document: references, tables, record keys, cycles, and
//! table documents.

use std::collections::{BTreeMap, BTreeSet};

use super::diagnostic::{Code, Diagnostic};
use super::path::ContractPath;
use super::{Function, Literal, ObjectShape, Shape, SourceLocation, Table, field_name_problem};

mod cycles;
mod documents;
#[cfg(test)]
mod tests;

/// The table every contract has, holding uploaded files.
const STORAGE_TABLE: &str = "_storage";

/// Checks how declarations that read without problems fit together; the reader sorts the result.
pub(super) fn validate(
    functions: &[Function],
    tables: &[Table],
    types: &BTreeMap<String, Shape>,
) -> Vec<Diagnostic> {
    let mut validator =
        Validator { types, tables: BTreeSet::new(), diagnostics: Vec::new(), source: None };
    validator.check_unique_declarations(functions, tables);
    let references = validator.check_types();
    for table in tables {
        let path = ContractPath::table(&table.name).member("document");
        validator.check_shape(&table.document, &path, &mut BTreeSet::new());
        validator.check_document(table);
    }
    for function in functions {
        validator.source = function.source.as_ref();
        let path = ContractPath::function(&function.path);
        validator.check_object(
            &function.arguments,
            &path.member("arguments"),
            &mut BTreeSet::new(),
        );
        validator.check_shape(&function.result, &path.member("result"), &mut BTreeSet::new());
    }
    validator.source = None;
    validator.report_cycles(&references);
    validator.diagnostics
}

struct Validator<'a> {
    types: &'a BTreeMap<String, Shape>,
    /// Declared table names and [`STORAGE_TABLE`].
    tables: BTreeSet<&'a str>,
    diagnostics: Vec<Diagnostic>,
    /// The backend source of the function being checked, attributed to every diagnostic in it.
    source: Option<&'a SourceLocation>,
}

impl<'a> Validator<'a> {
    fn check_unique_declarations(&mut self, functions: &'a [Function], tables: &'a [Table]) {
        let mut paths = BTreeSet::new();
        for function in functions.iter().filter(|function| !paths.insert(function.path.as_str())) {
            let message = "More than one function has this Convex address.";
            self.report(Code::DuplicateFunction, message, ContractPath::function(&function.path));
        }
        for table in tables {
            if !self.tables.insert(&table.name) {
                let message = "More than one table has this name.";
                self.report(Code::DuplicateTable, message, ContractPath::table(&table.name));
            }
        }
        self.tables.insert(STORAGE_TABLE);
    }

    /// Checks every named type, returning the names each one refers to directly.
    fn check_types(&mut self) -> BTreeMap<&'a str, BTreeSet<&'a str>> {
        let types = self.types;
        let mut references = BTreeMap::new();
        for (name, shape) in types {
            let mut referenced = BTreeSet::new();
            self.check_shape(shape, &ContractPath::named_type(name), &mut referenced);
            references.insert(name.as_str(), referenced);
        }
        references
    }

    /// Reports unknown tables, dangling references, and invalid record keys inside `shape`,
    /// collecting the names it refers to.
    fn check_shape(
        &mut self,
        shape: &'a Shape,
        path: &ContractPath,
        references: &mut BTreeSet<&'a str>,
    ) {
        match shape {
            Shape::Id { table } if !self.tables.contains(table.as_str()) => {
                let message = format!("The ID refers to undefined table `{table}`.");
                self.report(Code::UnknownTable, message, path.clone());
            }
            Shape::Array { element } => {
                self.check_shape(element, &path.member("element"), references)
            }
            Shape::Object(object) => self.check_object(object, path, references),
            Shape::Record { key, value } => {
                self.check_shape(key, &path.member("key"), references);
                self.check_shape(value, &path.member("value"), references);
                if !is_valid_record_key(key, self.types, &mut BTreeSet::new()) {
                    let message = "Record keys must be a string, ID, string literal Convex accepts as a field name, or a union of those.";
                    self.report(Code::InvalidRecordKey, message, path.member("key"));
                }
            }
            Shape::Union { variants } => {
                self.check_list(variants, &path.member("variants"), references)
            }
            Shape::Tuple { elements } => {
                self.check_list(elements, &path.member("elements"), references)
            }
            Shape::Ref { name } => {
                references.insert(name);
                if !self.types.contains_key(name) {
                    let message = format!("The reference names undefined type `{name}`.");
                    self.report(Code::DanglingReference, message, path.clone());
                }
            }
            _ => {}
        }
    }

    fn check_object(
        &mut self,
        object: &'a ObjectShape,
        path: &ContractPath,
        references: &mut BTreeSet<&'a str>,
    ) {
        for field in &object.fields {
            self.check_shape(&field.shape, &path.key(&field.name), references);
        }
    }

    fn check_list(
        &mut self,
        shapes: &'a [Shape],
        path: &ContractPath,
        references: &mut BTreeSet<&'a str>,
    ) {
        for (index, shape) in shapes.iter().enumerate() {
            self.check_shape(shape, &path.index(index), references);
        }
    }

    /// Reports each cycle of named types once, at its first member in name order.
    fn report_cycles(&mut self, references: &BTreeMap<&'a str, BTreeSet<&'a str>>) {
        for cycle in cycles::cycles(references) {
            let Some(first) = cycle.first() else { continue };
            let members: Vec<String> = cycle.iter().map(|name| format!("`{name}`")).collect();
            let message = format!(
                "Recursive shapes are unsupported; these named types refer to each other: {}.",
                members.join(", ")
            );
            self.report(Code::RecursiveReference, message, ContractPath::named_type(first));
        }
    }

    fn report(&mut self, code: Code, message: impl Into<String>, path: ContractPath) {
        let diagnostic =
            Diagnostic::contract(code, message, Some(path)).with_source(self.source.cloned());
        self.diagnostics.push(diagnostic);
    }
}

/// Whether `shape` is a string, ID, string literal, or a union of those, through references.
///
/// Unresolved and recursive references count as valid: they have their own diagnostics.
fn is_valid_record_key<'a>(
    shape: &'a Shape,
    types: &'a BTreeMap<String, Shape>,
    visited: &mut BTreeSet<&'a str>,
) -> bool {
    match shape {
        Shape::String | Shape::Id { .. } => true,
        Shape::Literal(Literal::String(key)) => field_name_problem(key).is_none(),
        Shape::Union { variants } => {
            variants.iter().all(|variant| is_valid_record_key(variant, types, visited))
        }
        Shape::Ref { name } => match types.get(name) {
            Some(target) if visited.insert(name) => is_valid_record_key(target, types, visited),
            _ => true,
        },
        _ => false,
    }
}
