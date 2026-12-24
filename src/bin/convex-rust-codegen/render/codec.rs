//! Renders the `Encode`, `Decode`, and `ObjectKey` implementations of generated types.

use super::writer::Writer;
use crate::contract::Literal;
use crate::model::{
    EnumDeclaration, KindBranch, Matcher, Presence, StructField, ValueBranch, WireKind,
};
use crate::naming;

const DECODE_SIGNATURE: &str =
    "fn decode(value: ::rust_convex::Value) -> Result<Self, ::rust_convex::DecodeError> {";

pub(super) fn encode_struct(writer: &mut Writer, name: &str, fields: &[StructField]) {
    writer.blank();
    writer.open(&format!("impl ::rust_convex::Encode for {name} {{"));
    writer.open("fn encode(&self) -> ::rust_convex::Value {");
    if fields.is_empty() {
        writer.line("::rust_convex::ObjectEncoder::new().finish()");
    } else {
        writer.line("let mut object = ::rust_convex::ObjectEncoder::new();");
        for field in fields {
            let rust_name = naming::escaped(&field.name);
            let wire = &field.wire_name;
            writer.line(&match field.presence {
                Presence::Required => format!("object.required({wire:?}, &self.{rust_name});"),
                Presence::Optional => {
                    format!("object.optional({wire:?}, self.{rust_name}.as_ref());")
                }
                Presence::OptionalNullable => format!("object.field({wire:?}, &self.{rust_name});"),
            });
        }
        writer.line("object.finish()");
    }
    writer.close("}");
    writer.close("}");
}

pub(super) fn decode_struct(writer: &mut Writer, name: &str, fields: &[StructField]) {
    writer.blank();
    writer.open(&format!("impl ::rust_convex::Decode for {name} {{"));
    writer.open(DECODE_SIGNATURE);
    if fields.is_empty() {
        writer.line("::rust_convex::ObjectDecoder::new(value)?;");
        writer.line("Ok(Self {})");
    } else {
        writer.line("let mut object = ::rust_convex::ObjectDecoder::new(value)?;");
        writer.open("Ok(Self {");
        for field in fields {
            let method = match field.presence {
                Presence::Required => "required",
                Presence::Optional => "optional",
                Presence::OptionalNullable => "field",
            };
            writer.line(&format!(
                "{}: object.{method}({:?})?,",
                naming::escaped(&field.name),
                field.wire_name
            ));
        }
        writer.close("})");
    }
    writer.close("}");
    writer.close("}");
}

pub(super) fn encode_enum(writer: &mut Writer, name: &str, declaration: &EnumDeclaration) {
    writer.blank();
    writer.open(&format!("impl ::rust_convex::Encode for {name} {{"));
    writer.open("fn encode(&self) -> ::rust_convex::Value {");
    writer.open("match self {");
    for variant in &declaration.variants {
        match (&variant.literal, &variant.payload) {
            (Some(literal), _) => writer.line(&format!(
                "Self::{} => {},",
                naming::escaped(&variant.name),
                literal_value(literal)
            )),
            (None, _) => writer.line(&format!(
                "Self::{}(value) => ::rust_convex::Encode::encode(value),",
                naming::escaped(&variant.name)
            )),
        }
    }
    writer.close("}");
    writer.close("}");
    writer.close("}");
}

pub(super) fn decode_enum(writer: &mut Writer, name: &str, declaration: &EnumDeclaration) {
    writer.blank();
    writer.open(&format!("impl ::rust_convex::Decode for {name} {{"));
    writer.open(DECODE_SIGNATURE);
    match declaration.branches.as_slice() {
        [only] => render_matcher(writer, only),
        branches => {
            writer.open("match value.kind() {");
            for branch in branches {
                writer.open(&format!(
                    "::rust_convex::ValueKind::{} => {{",
                    kind_variant(branch.kind)
                ));
                render_matcher(writer, branch);
                writer.close("}");
            }
            let expected =
                list(branches.iter().map(|branch| kind_name(branch.kind).to_owned()).collect());
            writer.line(&format!(
                "_ => Err(::rust_convex::DecodeError::unexpected({expected:?}, &value)),"
            ));
            writer.close("}");
        }
    }
    writer.close("}");
    writer.close("}");
}

/// Renders the expression that decodes `value` for one wire kind.
fn render_matcher(writer: &mut Writer, branch: &KindBranch) {
    match &branch.matcher {
        Matcher::Single(variant) => {
            writer.line(&format!(
                "Ok(Self::{}(::rust_convex::Decode::decode(value)?))",
                naming::escaped(variant)
            ));
        }
        Matcher::Values(branches) => {
            writer.open("match &value {");
            for value_branch in branches {
                let pattern = literal_pattern(branch.kind, &value_branch.values, "found");
                writer.line(&format!("{pattern} => {},", construct(value_branch, "value")));
            }
            let expected = expected_literals(branches);
            writer.line(&format!(
                "_ => Err(::rust_convex::DecodeError::unexpected({expected:?}, &value)),"
            ));
            writer.close("}");
        }
        Matcher::Discriminant { field, branches } => {
            writer.line("let object = ::rust_convex::ObjectDecoder::new(value)?;");
            writer.open(&format!("match object.discriminant({field:?})? {{"));
            for value_branch in branches {
                for kind in
                    [WireKind::Boolean, WireKind::String, WireKind::Float64, WireKind::Int64]
                {
                    let values: Vec<Literal> = value_branch
                        .values
                        .iter()
                        .filter(|value| literal_kind(value) == kind)
                        .cloned()
                        .collect();
                    if !values.is_empty() {
                        let pattern = literal_pattern(kind, &values, "tag");
                        writer.line(&format!(
                            "{pattern} => Ok(Self::{}(object.decode()?)),",
                            naming::escaped(&value_branch.variant)
                        ));
                    }
                }
            }
            let expected = expected_literals(branches);
            writer.line(&format!(
                "other => Err(::rust_convex::DecodeError::unexpected({expected:?}, other).at_key({field:?})),"
            ));
            writer.close("}");
        }
    }
}

fn construct(branch: &ValueBranch, value: &str) -> String {
    if branch.decodes_payload {
        format!(
            "Ok(Self::{}(::rust_convex::Decode::decode({value})?))",
            naming::escaped(&branch.variant)
        )
    } else {
        format!("Ok(Self::{})", naming::escaped(&branch.variant))
    }
}

/// A match arm pattern accepting exactly `values`, which all have wire kind `kind`, binding the
/// matched scalar to `binding` where a guard needs it.
fn literal_pattern(kind: WireKind, values: &[Literal], binding: &str) -> String {
    let guard = |comparisons: Vec<String>| comparisons.join(" || ");
    match kind {
        WireKind::String => {
            let comparisons = values
                .iter()
                .filter_map(|value| match value {
                    Literal::String(text) => Some(format!("{binding} == {text:?}")),
                    _ => None,
                })
                .collect();
            format!("::rust_convex::Value::String({binding}) if {}", guard(comparisons))
        }
        WireKind::Float64 => {
            let comparisons = values
                .iter()
                .filter_map(|value| match value {
                    Literal::Float64(number) => Some(format!("*{binding} == {number:?}")),
                    _ => None,
                })
                .collect();
            format!("::rust_convex::Value::Float64({binding}) if {}", guard(comparisons))
        }
        WireKind::Boolean | WireKind::Int64 => {
            let alternatives: Vec<String> = values.iter().map(pattern_literal).collect();
            format!("::rust_convex::Value::{}({})", kind_variant(kind), alternatives.join(" | "))
        }
        WireKind::Bytes | WireKind::Array | WireKind::Object => "_".to_owned(),
    }
}

/// A boolean or Int64 literal as a pattern.
fn pattern_literal(literal: &Literal) -> String {
    match literal {
        Literal::Boolean(flag) => flag.to_string(),
        Literal::Int64(i64::MIN) => "i64::MIN".to_owned(),
        Literal::Int64(number) => number.to_string(),
        Literal::String(text) => format!("{text:?}"),
        Literal::Float64(number) => format!("{number:?}"),
    }
}

/// The `Value` expression a literal encodes as.
fn literal_value(literal: &Literal) -> String {
    match literal {
        Literal::String(text) => format!("::rust_convex::Value::String({text:?}.to_owned())"),
        Literal::Boolean(flag) => format!("::rust_convex::Value::Boolean({flag})"),
        Literal::Float64(number) => format!("::rust_convex::Value::Float64({number:?})"),
        Literal::Int64(_) => format!("::rust_convex::Value::Int64({})", pattern_literal(literal)),
    }
}

pub(super) fn object_key(writer: &mut Writer, name: &str, declaration: &EnumDeclaration) {
    let keys: Vec<(String, &str)> = declaration
        .variants
        .iter()
        .filter_map(|variant| match &variant.literal {
            Some(Literal::String(text)) => Some((naming::escaped(&variant.name), text.as_str())),
            _ => None,
        })
        .collect();
    writer.blank();
    writer.open(&format!("impl ::rust_convex::ObjectKey for {name} {{"));
    writer.open("fn as_key(&self) -> &str {");
    writer.open("match self {");
    for (variant, key) in &keys {
        writer.line(&format!("Self::{variant} => {key:?},"));
    }
    writer.close("}");
    writer.close("}");
    writer.blank();
    writer.open("fn from_key(key: String) -> Result<Self, ::rust_convex::DecodeError> {");
    writer.open("match key.as_str() {");
    for (variant, key) in &keys {
        writer.line(&format!("{key:?} => Ok(Self::{variant}),"));
    }
    let expected = list(keys.iter().map(|(_, key)| format!("{key:?}")).collect());
    writer.line(&format!(
        "_ => Err(::rust_convex::DecodeError::unexpected({expected:?}, &::rust_convex::Value::String(key))),"
    ));
    writer.close("}");
    writer.close("}");
    writer.close("}");
}

fn expected_literals(branches: &[ValueBranch]) -> String {
    let mut descriptions = Vec::new();
    for branch in branches {
        descriptions.extend(branch.values.iter().map(|value| match value {
            Literal::String(text) => format!("{text:?}"),
            Literal::Boolean(flag) => flag.to_string(),
            Literal::Float64(number) => format!("{number:?}"),
            Literal::Int64(number) => format!("Int64 {number}"),
        }));
    }
    list(descriptions)
}

/// `a`, `a or b`, or `a, b, or c`.
fn list(items: Vec<String>) -> String {
    match items.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [first, second] => format!("{first} or {second}"),
        [rest @ .., last] => format!("{}, or {last}", rest.join(", ")),
    }
}

fn literal_kind(literal: &Literal) -> WireKind {
    match literal {
        Literal::String(_) => WireKind::String,
        Literal::Boolean(_) => WireKind::Boolean,
        Literal::Float64(_) => WireKind::Float64,
        Literal::Int64(_) => WireKind::Int64,
    }
}

fn kind_variant(kind: WireKind) -> &'static str {
    match kind {
        WireKind::Boolean => "Boolean",
        WireKind::String => "String",
        WireKind::Float64 => "Float64",
        WireKind::Int64 => "Int64",
        WireKind::Bytes => "Bytes",
        WireKind::Array => "Array",
        WireKind::Object => "Object",
    }
}

fn kind_name(kind: WireKind) -> &'static str {
    match kind {
        WireKind::Boolean => "boolean",
        WireKind::String => "string",
        WireKind::Float64 => "float64",
        WireKind::Int64 => "int64",
        WireKind::Bytes => "bytes",
        WireKind::Array => "array",
        WireKind::Object => "object",
    }
}
