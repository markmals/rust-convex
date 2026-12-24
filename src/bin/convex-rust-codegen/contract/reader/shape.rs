use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::Reader;
use crate::contract::diagnostic::Code;
use crate::contract::path::ContractPath;
use crate::contract::{FieldShape, Int64Semantic, Literal, ObjectShape, Shape, field_name_problem};
use crate::json::JsonValue;

const INT64_SEMANTICS: &[(&str, Int64Semantic)] =
    &[("commitTimestamp", Int64Semantic::CommitTimestamp)];
const FIELD_KEYS: &[&str] = &["name", "optional", "type"];

impl Reader {
    pub(super) fn read_shape(&mut self, node: &JsonValue, path: &ContractPath) -> Option<Shape> {
        if !matches!(node, JsonValue::Object(_)) {
            let message = format!("Expected a shape object, found {}.", node.kind_description());
            self.report(Code::InvalidValue, message, path.clone());
            return None;
        }
        let Some(kind) = node.member("kind") else {
            self.report(Code::MissingKey, "The shape has no `kind`.", path.clone());
            return None;
        };
        let Some(kind) = kind.as_str() else {
            self.report(Code::InvalidValue, "Expected `kind` to be a string.", path.clone());
            return None;
        };
        if let Some(shape) = leaf_shape(kind) {
            self.object_members(node, path, &["kind"], &[])?;
            return Some(shape);
        }
        self.read_composite(kind, node, path)
    }

    /// A shape whose kind has members besides `kind`.
    fn read_composite(
        &mut self,
        kind: &str,
        node: &JsonValue,
        path: &ContractPath,
    ) -> Option<Shape> {
        match kind {
            "int64" => self.read_int64(node, path),
            "id" => {
                let table = self.read_member(node, path, "table")?;
                Some(Shape::Id { table: self.non_empty_string(table, path.member("table"))? })
            }
            "array" => {
                let element = self.read_member(node, path, "element")?;
                let element = self.read_shape(element, &path.member("element"))?;
                Some(Shape::Array { element: Box::new(element) })
            }
            "object" => {
                let fields = self.read_member(node, path, "fields")?;
                Some(Shape::Object(ObjectShape { fields: self.read_fields(fields, path)? }))
            }
            "record" => self.read_record(node, path),
            "union" => self.read_union(node, path),
            "literal" => {
                let value = self.read_member(node, path, "value")?;
                Some(Shape::Literal(self.read_literal(value, path)?))
            }
            "tuple" => {
                let elements = self.read_member(node, path, "elements")?;
                let elements = self.read_shape_list(elements, path.member("elements"))?;
                Some(Shape::Tuple { elements })
            }
            "ref" => {
                let name = self.read_member(node, path, "name")?;
                Some(Shape::Ref { name: self.non_empty_string(name, path.member("name"))? })
            }
            _ => {
                let message = format!("Unknown shape kind `{kind}`.");
                self.report(Code::UnknownShapeKind, message, path.clone());
                None
            }
        }
    }

    /// The one required member of a shape whose only other member is `kind`.
    fn read_member<'a>(
        &mut self,
        node: &'a JsonValue,
        path: &ContractPath,
        key: &'static str,
    ) -> Option<&'a JsonValue> {
        self.object_members(node, path, &["kind", key], &[key])?.get(key).copied()
    }

    fn read_int64(&mut self, node: &JsonValue, path: &ContractPath) -> Option<Shape> {
        let members = self.object_members(node, path, &["kind", "semantic"], &[])?;
        let semantic = match members.get("semantic") {
            Some(semantic) => {
                Some(self.enumeration(semantic, path.member("semantic"), INT64_SEMANTICS)?)
            }
            None => None,
        };
        Some(Shape::Int64 { semantic })
    }

    fn read_record(&mut self, node: &JsonValue, path: &ContractPath) -> Option<Shape> {
        let members =
            self.object_members(node, path, &["key", "kind", "value"], &["key", "value"])?;
        let key = members.get("key").and_then(|key| self.read_shape(key, &path.member("key")));
        let value =
            members.get("value").and_then(|value| self.read_shape(value, &path.member("value")));
        Some(Shape::Record { key: Box::new(key?), value: Box::new(value?) })
    }

    fn read_union(&mut self, node: &JsonValue, path: &ContractPath) -> Option<Shape> {
        let variants = self.read_member(node, path, "variants")?;
        let variants = self.read_shape_list(variants, path.member("variants"))?;
        if variants.is_empty() {
            self.report(Code::EmptyUnion, "A union needs at least one variant.", path.clone());
            return None;
        }
        Some(Shape::Union { variants })
    }

    /// Reads every element, reporting each problem, and fails if any element did.
    fn read_shape_list(&mut self, node: &JsonValue, path: ContractPath) -> Option<Vec<Shape>> {
        let JsonValue::Array(elements) = node else {
            self.report(Code::InvalidValue, "Expected an array of shapes.", path);
            return None;
        };
        let mut shapes = Vec::with_capacity(elements.len());
        let mut complete = true;
        for (index, element) in elements.iter().enumerate() {
            match self.read_shape(element, &path.index(index)) {
                Some(shape) => shapes.push(shape),
                None => complete = false,
            }
        }
        complete.then_some(shapes)
    }

    /// An object's fields, sorted by name; each field's path is the object's path keyed by name.
    fn read_fields(
        &mut self,
        node: &JsonValue,
        object_path: &ContractPath,
    ) -> Option<Vec<FieldShape>> {
        let JsonValue::Array(elements) = node else {
            let message = "Expected `fields` to be an array.";
            self.report(Code::InvalidValue, message, object_path.clone());
            return None;
        };
        let mut fields = Vec::with_capacity(elements.len());
        let mut complete = true;
        for (index, element) in elements.iter().enumerate() {
            match self.read_field(element, object_path, index) {
                Some(field) => fields.push(field),
                None => complete = false,
            }
        }
        fields.sort_by(|left, right| left.name.cmp(&right.name));
        for pair in fields.windows(2) {
            if let [previous, field] = pair
                && previous.name == field.name
            {
                let message = "The object defines the field more than once.";
                self.report(Code::DuplicateField, message, object_path.key(&field.name));
                complete = false;
            }
        }
        complete.then_some(fields)
    }

    fn read_field(
        &mut self,
        node: &JsonValue,
        object_path: &ContractPath,
        index: usize,
    ) -> Option<FieldShape> {
        let name = node.member("name").and_then(JsonValue::as_str);
        let path = name.map_or_else(
            || object_path.member("fields").index(index),
            |name| object_path.key(name),
        );
        let members = self.object_members(node, &path, FIELD_KEYS, FIELD_KEYS)?;
        let optional = match members.get("optional").copied() {
            Some(JsonValue::Bool(optional)) => Some(*optional),
            Some(_) => {
                self.report(
                    Code::InvalidValue,
                    "Expected `optional` to be a boolean.",
                    path.clone(),
                );
                None
            }
            None => None,
        };
        let shape = members.get("type").and_then(|shape| self.read_shape(shape, &path));
        let Some(name) = name else {
            self.report(Code::InvalidValue, "Expected the field `name` to be a string.", path);
            return None;
        };
        if let Some(problem) = field_name_problem(name) {
            let message = format!("The field name is not one Convex accepts: {problem}.");
            self.report(Code::InvalidValue, message, path);
            return None;
        }
        Some(FieldShape { name: name.to_owned(), shape: shape?, optional: optional? })
    }

    fn read_literal(&mut self, node: &JsonValue, path: &ContractPath) -> Option<Literal> {
        let (literal, message) = match node {
            JsonValue::String(text) => return Some(Literal::String(text.clone())),
            JsonValue::Bool(flag) => return Some(Literal::Boolean(*flag)),
            JsonValue::Number(number) => (
                Some(number.to_f64()).filter(|value| value.is_finite()).map(Literal::Float64),
                "Number literals must be finite Float64 values.",
            ),
            JsonValue::Object(members) => (
                decode_int64_envelope(members).map(Literal::Int64),
                r#"Int64 literals must be a canonical {"$integer": "<base64 of 8 little-endian bytes>"} envelope."#,
            ),
            JsonValue::Null | JsonValue::Array(_) => {
                (None, "Literals must be a string, boolean, finite number, or Int64 envelope.")
            }
        };
        if literal.is_none() {
            self.report(Code::InvalidLiteral, message, path.clone());
        }
        literal
    }
}

/// The shape of a kind that has no members besides `kind`.
fn leaf_shape(kind: &str) -> Option<Shape> {
    match kind {
        "string" => Some(Shape::String),
        "boolean" => Some(Shape::Boolean),
        "float64" => Some(Shape::Float64),
        "bytes" => Some(Shape::Bytes),
        "null" => Some(Shape::Null),
        "dynamic" => Some(Shape::Dynamic),
        _ => None,
    }
}

/// Decodes `{"$integer": <base64>}` whose base64 is the canonical, padded encoding of exactly
/// eight bytes: a little-endian two's-complement Int64.
fn decode_int64_envelope(members: &[(String, JsonValue)]) -> Option<i64> {
    let [(key, JsonValue::String(encoded))] = members else {
        return None;
    };
    if key != "$integer" {
        return None;
    }
    let mut bytes = [0_u8; 8];
    let length = STANDARD.decode_slice(encoded, &mut bytes).ok()?;
    let mut canonical = [0_u8; 12];
    let canonical_length = STANDARD.encode_slice(bytes, &mut canonical).ok()?;
    let is_canonical = canonical.get(..canonical_length) == Some(encoded.as_bytes());
    (length == bytes.len() && is_canonical).then(|| i64::from_le_bytes(bytes))
}
