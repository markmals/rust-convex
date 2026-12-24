//! Lowering shapes to Rust types, declaring the structs and enums they need.

use super::names::{NameKind, Registration, Scope};
use super::unions::Normalized;
use super::{Lowerer, code};
use crate::contract::diagnostic::Code;
use crate::contract::path::ContractPath;
use crate::contract::{FieldShape, Int64Semantic, Literal, ObjectShape, Shape};
use crate::model::{ItemKind, ItemPath, Presence, RustType, StructField};
use crate::naming;

/// Where the declarations a shape needs are placed.
#[derive(Debug, Clone)]
pub(super) enum Parent {
    /// Directly in this module, beside the declaration being lowered.
    Module(Vec<String>),
    /// In the module of types nested in this item.
    Owner(ItemPath),
}

/// How a nested declaration gets its name.
#[derive(Debug, Clone)]
pub(super) enum Naming {
    /// The position's own path is a `[names]` key that can rename the type.
    Position(ContractPath),
    /// The name derives from a field or variant, which `[names]` renames through this path.
    Derived(ContractPath),
}

/// A lowered shape: its Rust type, and whether that type already accepts `null`.
pub(super) struct Lowered {
    pub(super) rust_type: RustType,
    pub(super) nullable: bool,
}

impl Lowered {
    fn plain(rust_type: RustType) -> Self {
        Self { rust_type, nullable: false }
    }
}

/// The largest tuple `rust_convex` implements `Encode` and `Decode` for.
const MAX_TUPLE_LENGTH: usize = 12;

impl<'c> Lowerer<'c> {
    /// Lowers a shape that must be addressable as `item`: a struct or enum takes the name
    /// directly; anything else becomes a type alias, with a `Value` suffix on a nullable
    /// declaration it needs.
    pub(super) fn lower_nominal(
        &mut self,
        shape: &'c Shape,
        path: &ContractPath,
        item: &ItemPath,
        documentation: Vec<String>,
    ) {
        let name = item.last().cloned().unwrap_or_default();
        match self.normalize(shape, path) {
            Normalized::Invalid => {}
            Normalized::Single(Shape::Object(object), object_path) => {
                self.emit_struct(object, &object_path, item, documentation);
            }
            Normalized::Single(literal @ Shape::Literal(_), literal_path) => {
                let variant_path = literal_path.member("value");
                self.emit_union(&[(literal, variant_path)], &literal_path, item, documentation);
            }
            Normalized::Literals(variants, false) | Normalized::Union(variants, false) => {
                self.emit_union(&variants, path, item, documentation);
            }
            Normalized::Nullable(Shape::Object(_) | Shape::Literal(_), _)
            | Normalized::Literals(_, true)
            | Normalized::Union(_, true) => {
                self.alias_nominal(shape, path, item, &format!("{name}Value"), documentation);
            }
            Normalized::Null | Normalized::Single(..) | Normalized::Nullable(..) => {
                self.alias_nominal(shape, path, item, &name, documentation);
            }
        }
    }

    fn alias_nominal(
        &mut self,
        shape: &'c Shape,
        path: &ContractPath,
        item: &ItemPath,
        base: &str,
        documentation: Vec<String>,
    ) {
        let module = item.split_last().map(|(_, module)| module.to_vec()).unwrap_or_default();
        let lowered = self.lower_shape(
            shape,
            path,
            &Parent::Module(module),
            base,
            &Naming::Derived(path.clone()),
        );
        self.insert_item(item, documentation, ItemKind::Alias(lowered.rust_type));
    }

    pub(super) fn lower_shape(
        &mut self,
        shape: &'c Shape,
        path: &ContractPath,
        parent: &Parent,
        base: &str,
        naming: &Naming,
    ) -> Lowered {
        match self.normalize(shape, path) {
            Normalized::Invalid => Lowered { rust_type: RustType::Value, nullable: true },
            Normalized::Null => Lowered { rust_type: RustType::Unit, nullable: true },
            Normalized::Single(single, single_path) => {
                self.lower_single(single, &single_path, parent, base, naming)
            }
            Normalized::Nullable(inner, inner_path) => {
                let lowered = self.lower_single(inner, &inner_path, parent, base, naming);
                Lowered { rust_type: RustType::Option(Box::new(lowered.rust_type)), nullable: true }
            }
            Normalized::Literals(variants, nullable) | Normalized::Union(variants, nullable) => {
                let item = self.declare_nested(parent, base, naming, path);
                let documentation = vec![format!("One of the values allowed at {}.", code(path))];
                self.emit_union(&variants, path, &item, documentation);
                let named = RustType::Named(item);
                let rust_type = if nullable { RustType::Option(Box::new(named)) } else { named };
                Lowered { rust_type, nullable }
            }
        }
    }

    fn lower_single(
        &mut self,
        shape: &'c Shape,
        path: &ContractPath,
        parent: &Parent,
        base: &str,
        naming: &Naming,
    ) -> Lowered {
        let rust_type = match shape {
            Shape::String => RustType::String,
            Shape::Boolean => RustType::Bool,
            Shape::Float64 => RustType::F64,
            Shape::Int64 { .. } => RustType::I64,
            Shape::Bytes => RustType::Bytes,
            Shape::Null => return Lowered { rust_type: RustType::Unit, nullable: true },
            // `normalize` never yields a nested union; treat one like `dynamic` if it did.
            Shape::Dynamic | Shape::Union { .. } => {
                return Lowered { rust_type: RustType::Value, nullable: true };
            }
            Shape::Id { table } => {
                RustType::Id(self.table_types.get(table).cloned().unwrap_or_default())
            }
            Shape::Ref { name } => {
                let item = self.named_types.get(name).cloned().unwrap_or_default();
                return Lowered {
                    rust_type: RustType::Named(item),
                    nullable: self.is_nullable(shape),
                };
            }
            Shape::Array { element } => {
                let element_path = path.member("element");
                let naming = Naming::Position(element_path.clone());
                let lowered = self.lower_shape(
                    element,
                    &element_path,
                    parent,
                    &format!("{base}Element"),
                    &naming,
                );
                RustType::Vec(Box::new(lowered.rust_type))
            }
            Shape::Record { key, value } => self.lower_record(key, value, path, parent, base),
            Shape::Tuple { elements } => self.lower_tuple(elements, path, parent, base),
            Shape::Object(object) => {
                let item = self.declare_nested(parent, base, naming, path);
                self.emit_struct(
                    object,
                    path,
                    &item,
                    vec![format!("The object at {}.", code(path))],
                );
                RustType::Named(item)
            }
            Shape::Literal(_) => {
                let item = self.declare_nested(parent, base, naming, path);
                let documentation =
                    vec![format!("The single literal value allowed at {}.", code(path))];
                self.emit_union(&[(shape, path.member("value"))], path, &item, documentation);
                RustType::Named(item)
            }
        };
        Lowered::plain(rust_type)
    }

    fn lower_record(
        &mut self,
        key: &'c Shape,
        value: &'c Shape,
        path: &ContractPath,
        parent: &Parent,
        base: &str,
    ) -> RustType {
        let key_type =
            self.lower_record_key(key, &path.member("key"), parent, &format!("{base}Key"));
        let value_path = path.member("value");
        let naming = Naming::Position(value_path.clone());
        let value = self.lower_shape(value, &value_path, parent, &format!("{base}Value"), &naming);
        RustType::Map { key: Box::new(key_type), value: Box::new(value.rust_type) }
    }

    fn lower_tuple(
        &mut self,
        elements: &'c [Shape],
        path: &ContractPath,
        parent: &Parent,
        base: &str,
    ) -> RustType {
        if elements.is_empty() || elements.len() > MAX_TUPLE_LENGTH {
            let message = format!(
                "Tuples of {} elements are unsupported; Rust generation supports 1 to {MAX_TUPLE_LENGTH}.",
                elements.len()
            );
            self.report(Code::UnsupportedTuple, message, path);
            return RustType::Value;
        }
        let types = elements
            .iter()
            .enumerate()
            .map(|(index, element)| {
                let element_path = path.member("elements").index(index);
                let naming = Naming::Position(element_path.clone());
                let element_base = format!("{base}Element{index}");
                self.lower_shape(element, &element_path, parent, &element_base, &naming).rust_type
            })
            .collect();
        RustType::Tuple(types)
    }

    fn lower_record_key(
        &mut self,
        shape: &'c Shape,
        path: &ContractPath,
        parent: &Parent,
        base: &str,
    ) -> RustType {
        if let Shape::Ref { name } = shape
            && let Some(item) = self.named_types.get(name).cloned()
            && let Some(key_type) = self.named_key_type(name)
        {
            self.record_keys.insert(key_type);
            return RustType::Named(item);
        }
        let mut parts = KeyParts::default();
        self.collect_key_parts(shape, path, &mut parts);
        if parts.has_string {
            return RustType::String;
        }
        if let Some(table) = parts.tables.first() {
            if parts.tables.len() == 1 && parts.literals.is_empty() {
                return RustType::Id(self.table_types.get(table).cloned().unwrap_or_default());
            }
            let message = "Record key variants overlap: document IDs are strings, so they cannot share a key union with IDs of another table or with literals.";
            self.report(Code::OverlappingUnion, message.to_owned(), path);
            return RustType::String;
        }
        let item = self.declare_nested(parent, base, &Naming::Position(path.clone()), path);
        self.emit_union(
            &parts.literals,
            path,
            &item,
            vec![format!("The keys allowed at {}.", code(path))],
        );
        self.record_keys.insert(item.clone());
        RustType::Named(item)
    }

    /// The named type a record key reference ends at, when that type can key a record as it is
    /// declared: a string, an ID, or an enum of string literals. A key that also reaches another
    /// named union gets its own enum of every literal instead, because the declared enum would
    /// hold that union as a data-carrying variant.
    fn named_key_type(&self, name: &str) -> Option<ItemPath> {
        let mut current = name;
        while let Some(Shape::Ref { name: next }) = self.contract.types.get(current) {
            current = next;
        }
        let usable = match self.contract.types.get(current)? {
            Shape::String | Shape::Id { .. } | Shape::Literal(Literal::String(_)) => true,
            union @ Shape::Union { .. } => only_string_literals(union),
            _ => false,
        };
        usable.then(|| self.named_types.get(current).cloned()).flatten()
    }

    fn collect_key_parts(&self, shape: &'c Shape, path: &ContractPath, parts: &mut KeyParts<'c>) {
        match shape {
            Shape::String => parts.has_string = true,
            Shape::Id { table } => {
                if !parts.tables.contains(table) {
                    parts.tables.push(table.clone());
                }
            }
            Shape::Literal(_) => {
                if !parts.literals.iter().any(|(existing, _)| *existing == shape) {
                    parts.literals.push((shape, path.clone()));
                }
            }
            Shape::Union { variants } => {
                for (index, variant) in variants.iter().enumerate() {
                    self.collect_key_parts(variant, &path.member("variants").index(index), parts);
                }
            }
            Shape::Ref { name } => {
                if let Some(target) = self.contract.types.get(name) {
                    self.collect_key_parts(target, &ContractPath::named_type(name), parts);
                }
            }
            // Contract validation rejects every other record key shape.
            _ => {}
        }
    }

    pub(super) fn emit_struct(
        &mut self,
        object: &'c ObjectShape,
        path: &ContractPath,
        item: &ItemPath,
        documentation: Vec<String>,
    ) {
        let fields = self.lower_fields(object, path, item, "field");
        self.insert_item(item, documentation, ItemKind::Struct { fields, request: None });
    }

    pub(super) fn lower_fields(
        &mut self,
        object: &'c ObjectShape,
        object_path: &ContractPath,
        owner: &ItemPath,
        role: &str,
    ) -> Vec<StructField> {
        self.scopes.entry(owner.clone()).or_insert_with(Scope::members);
        let mut fields = Vec::new();
        for field in &object.fields {
            let path = object_path.key(&field.name);
            let (name, type_base) = match self.overrides.take(&path) {
                Some(name) => {
                    let base = naming::upper_camel(&name).unwrap_or_else(|| name.clone());
                    (name, base)
                }
                None => match (naming::snake_case(&field.name), naming::upper_camel(&field.name)) {
                    (Some(name), Some(base)) => (name, base),
                    _ => {
                        self.unnameable(&path, role);
                        continue;
                    }
                },
            };
            let registration = Registration {
                name: &name,
                kind: NameKind::Field,
                label: format!("`{path}`"),
                key: Some(path.clone()),
            };
            self.register(owner, &registration, Some(&path));
            let parent = Parent::Owner(owner.clone());
            let lowered = self.lower_shape(
                &field.shape,
                &path,
                &parent,
                &type_base,
                &Naming::Derived(path.clone()),
            );
            fields.push(self.struct_field(field, name, lowered, role));
        }
        fields
    }

    fn struct_field(
        &self,
        field: &FieldShape,
        name: String,
        lowered: Lowered,
        role: &str,
    ) -> StructField {
        // `null` is `None` for an `Option`, and `Value::Null` for a dynamic `Value`.
        let nullable_option = lowered.nullable && !matches!(lowered.rust_type, RustType::Value);
        let (presence, declared) = match (field.optional, lowered.nullable) {
            (false, _) => (Presence::Required, lowered.rust_type),
            (true, true) => {
                (Presence::OptionalNullable, RustType::Field(Box::new(lowered.rust_type)))
            }
            (true, false) => (Presence::Optional, RustType::Option(Box::new(lowered.rust_type))),
        };
        let documentation = self.field_documentation(field, role, presence, nullable_option);
        StructField { name, wire_name: field.name.clone(), declared, presence, documentation }
    }

    fn field_documentation(
        &self,
        field: &FieldShape,
        role: &str,
        presence: Presence,
        nullable: bool,
    ) -> Vec<String> {
        let mut notes = Vec::new();
        match presence {
            Presence::Required if nullable => notes.push("Required; `None` sends `null`."),
            Presence::Required => {}
            Presence::Optional => notes.push("Omitted when `None`; an explicit `null` is invalid."),
            Presence::OptionalNullable if nullable => {
                notes.push(
                    "`Field::Omitted` leaves the key out, and `Field::Value(None)` sends `null`.",
                );
            }
            Presence::OptionalNullable => notes.push("`Field::Omitted` leaves the key out."),
        }
        match self.contract.resolve(&field.shape) {
            Shape::Float64 if field.name == "_creationTime" => {
                notes.push("Milliseconds since the Unix epoch.")
            }
            Shape::Int64 { semantic: Some(Int64Semantic::CommitTimestamp) } => {
                notes.push("A commit timestamp in nanoseconds, resolved by the backend.");
            }
            Shape::Dynamic => {
                notes.push("Explicitly dynamic: the contract gives this value no static type.")
            }
            _ => {}
        }
        let mut lines = vec![format!("The {} {role}.", code(&field.name))];
        if !notes.is_empty() {
            lines.push(String::new());
            lines.push(notes.join(" "));
        }
        lines
    }

    /// Declares a nested struct or enum and returns its item path.
    pub(super) fn declare_nested(
        &mut self,
        parent: &Parent,
        base: &str,
        naming: &Naming,
        origin: &ContractPath,
    ) -> ItemPath {
        let module = match parent {
            Parent::Module(module) => module.clone(),
            Parent::Owner(owner) => self.nested_module(owner, origin),
        };
        let (name, key, label) = match naming {
            Naming::Position(key) => {
                let name = self.overrides.take(key).unwrap_or_else(|| base.to_owned());
                (name, key.clone(), format!("the type at `{key}`"))
            }
            Naming::Derived(key) => (base.to_owned(), key.clone(), format!("the type of `{key}`")),
        };
        let registration =
            Registration { name: &name, kind: NameKind::Type, label, key: Some(key.clone()) };
        self.register(&module, &registration, Some(origin));
        let mut item = module;
        item.push(name);
        self.item_keys.insert(item.clone(), key);
        item
    }
}

/// Whether every leaf of an inline union, nested unions included, is a string literal.
fn only_string_literals(shape: &Shape) -> bool {
    match shape {
        Shape::Literal(Literal::String(_)) => true,
        Shape::Union { variants } => variants.iter().all(only_string_literals),
        _ => false,
    }
}

/// The parts of a record key union.
#[derive(Default)]
struct KeyParts<'c> {
    has_string: bool,
    tables: Vec<String>,
    literals: Vec<(&'c Shape, ContractPath)>,
}
