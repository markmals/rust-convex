//! Table documents must carry Convex's system fields, so generated code can rely on them.

use std::collections::BTreeSet;

use super::Validator;
use crate::contract::diagnostic::Code;
use crate::contract::path::ContractPath;
use crate::contract::{ObjectShape, Shape, Table};

impl<'a> Validator<'a> {
    /// Requires every statically known variant of the table's document to be an object with a
    /// required `_id` of the table's ID and a required Float64 `_creationTime`.
    pub(super) fn check_document(&mut self, table: &'a Table) {
        let path = ContractPath::table(&table.name).member("document");
        self.check_document_shape(&table.document, &table.name, &path, &mut BTreeSet::new());
    }

    fn check_document_shape(
        &mut self,
        shape: &'a Shape,
        table: &str,
        path: &ContractPath,
        visiting: &mut BTreeSet<&'a str>,
    ) {
        match shape {
            Shape::Dynamic => {}
            // Unresolved and recursive references have their own diagnostics.
            Shape::Ref { name } => {
                if let Some(referenced) = self.types.get(name)
                    && visiting.insert(name)
                {
                    self.check_document_shape(referenced, table, path, visiting);
                    visiting.remove(name.as_str());
                }
            }
            Shape::Union { variants } => {
                for (index, variant) in variants.iter().enumerate() {
                    let variant_path = path.member("variants").index(index);
                    self.check_document_shape(variant, table, &variant_path, visiting);
                }
            }
            Shape::Object(object) => {
                let is_own_id = |shape: &Shape| matches!(shape, Shape::Id { table: id_table } if id_table == table);
                self.check_system_field(object, "_id", path, is_own_id, "an ID for its own table");
                let is_float = |shape: &Shape| *shape == Shape::Float64;
                self.check_system_field(
                    object,
                    "_creationTime",
                    path,
                    is_float,
                    "Float64 milliseconds",
                );
            }
            _ => {
                let message = "A table document must be an object with required system fields.";
                self.report(Code::InvalidValue, message, path.clone());
            }
        }
    }

    /// Requires `name` to be a required field whose shape, after resolving references, is `dynamic`
    /// or satisfies `is_expected`.
    fn check_system_field(
        &mut self,
        object: &'a ObjectShape,
        name: &str,
        path: &ContractPath,
        is_expected: impl Fn(&Shape) -> bool,
        requirement: &str,
    ) {
        let Some(field) = object.fields.iter().find(|field| field.name == name && !field.optional)
        else {
            let message = format!("A table document requires a non-optional `{name}` field.");
            self.report(Code::InvalidValue, message, path.key(name));
            return;
        };
        let Some(shape) = self.resolve(&field.shape) else {
            return;
        };
        if *shape != Shape::Dynamic && !is_expected(shape) {
            let message = format!("The `{name}` system field must be {requirement}.");
            self.report(Code::InvalidValue, message, path.key(name));
        }
    }

    /// Follows references to a shape that is not one; `None` when one is unresolved or recursive.
    fn resolve(&self, mut shape: &'a Shape) -> Option<&'a Shape> {
        let mut visiting = BTreeSet::new();
        while let Shape::Ref { name } = shape {
            if !visiting.insert(name.as_str()) {
                return None;
            }
            shape = self.types.get(name)?;
        }
        Some(shape)
    }
}
