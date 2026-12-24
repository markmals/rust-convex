//! Names and decoding branches for the variants of a generated enum.

use super::Lowerer;
use super::unions::UnionPlan;
use crate::contract::path::ContractPath;
use crate::contract::{Literal, Shape};
use crate::model::{KindBranch, Matcher, ValueBranch, Variant, WireKind};
use crate::naming;

impl Lowerer<'_> {
    pub(super) fn default_variant_name(
        &self,
        shape: &Shape,
        tags: Option<&Vec<Literal>>,
    ) -> Option<String> {
        match shape {
            Shape::Literal(literal) => literal_variant_name(literal),
            Shape::Ref { name } => self.named_types.get(name).and_then(|item| item.last().cloned()),
            Shape::Object(_) => match tags.map(Vec::as_slice) {
                Some([Literal::String(tag)]) => naming::upper_camel(tag),
                _ => Some("Object".to_owned()),
            },
            Shape::String => Some("String".to_owned()),
            Shape::Id { .. } => Some("Id".to_owned()),
            Shape::Boolean => Some("Boolean".to_owned()),
            Shape::Float64 => Some("Float64".to_owned()),
            Shape::Int64 { .. } => Some("Int64".to_owned()),
            Shape::Bytes => Some("Bytes".to_owned()),
            Shape::Array { .. } => Some("Array".to_owned()),
            Shape::Tuple { .. } => Some("Tuple".to_owned()),
            Shape::Record { .. } => Some("Record".to_owned()),
            Shape::Null | Shape::Dynamic | Shape::Union { .. } => None,
        }
    }
}

/// The decoding branches of an enum, one per wire kind.
pub(super) fn branches<'c>(
    plan: &UnionPlan,
    variants: &[(&'c Shape, ContractPath)],
    lowered: &[Variant],
    literal_set: impl Fn(&'c Shape, WireKind) -> Vec<Literal>,
) -> Vec<KindBranch> {
    let name = |index: usize| lowered[index].name.clone();
    let value_branch = |index: usize, kind: WireKind| match variants[index].0 {
        Shape::Literal(literal) => ValueBranch {
            values: vec![literal.clone()],
            variant: name(index),
            decodes_payload: false,
        },
        shape => ValueBranch {
            values: literal_set(shape, kind),
            variant: name(index),
            decodes_payload: true,
        },
    };
    plan.groups
        .iter()
        .map(|(kind, indices)| {
            let matcher = match (indices.as_slice(), &plan.discriminant) {
                ([index], _) if !matches!(variants[*index].0, Shape::Literal(_)) => {
                    Matcher::Single(name(*index))
                }
                ([index], _) => Matcher::Values(vec![value_branch(*index, *kind)]),
                (_, Some(field)) if *kind == WireKind::Object => Matcher::Discriminant {
                    field: field.clone(),
                    branches: indices
                        .iter()
                        .map(|index| ValueBranch {
                            values: plan.tags.get(index).cloned().unwrap_or_default(),
                            variant: name(*index),
                            decodes_payload: true,
                        })
                        .collect(),
                },
                _ => Matcher::Values(
                    indices.iter().map(|index| value_branch(*index, *kind)).collect(),
                ),
            };
            KindBranch { kind: *kind, matcher }
        })
        .collect()
}

fn literal_variant_name(literal: &Literal) -> Option<String> {
    match literal {
        Literal::String(text) => naming::upper_camel(text),
        Literal::Boolean(flag) => Some(if *flag { "True" } else { "False" }.to_owned()),
        Literal::Float64(number) => Some(format!("Number{}", number_suffix(&float_text(*number)))),
        Literal::Int64(number) => Some(format!("Integer{}", number_suffix(&number.to_string()))),
    }
}

/// A float as an integer when it is one exactly representable, else its shortest decimal form.
fn float_text(number: f64) -> String {
    const EXACT_INTEGER_LIMIT: f64 = 9_007_199_254_740_992.0;
    if number.fract() == 0.0 && number.abs() < EXACT_INTEGER_LIMIT {
        format!("{number:.0}")
    } else {
        format!("{number:?}")
    }
}

fn number_suffix(text: &str) -> String {
    text.chars()
        .filter(|character| *character != '+')
        .map(|character| match character {
            '-' => "Minus".to_owned(),
            '.' => "_".to_owned(),
            other => other.to_string(),
        })
        .collect()
}

/// A literal as documentation and error messages show it.
pub(crate) fn describe(literal: &Literal) -> String {
    match literal {
        Literal::String(text) => format!("`{:?}`", text.replace('`', "'")),
        Literal::Boolean(flag) => format!("`{flag}`"),
        Literal::Float64(number) => format!("`{number:?}`"),
        Literal::Int64(number) => format!("Int64 `{number}`"),
    }
}
