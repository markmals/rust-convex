//! Union normalization and the proof that decoding a union never has to guess.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::names::{NameKind, Registration, Scope};
use super::shapes::{Naming, Parent};
use super::variants::{branches, describe};
use super::{Lowerer, code};
use crate::contract::diagnostic::Code;
use crate::contract::path::ContractPath;
use crate::contract::{Literal, ObjectShape, Shape};
use crate::model::{EnumDeclaration, ItemKind, ItemPath, Variant, WireKind};
use crate::naming;

/// A union after flattening, deduplication, and extraction of `null`.
pub(super) enum Normalized<'c> {
    /// An overlapping union, already reported.
    Invalid,
    Null,
    Single(&'c Shape, ContractPath),
    Nullable(&'c Shape, ContractPath),
    /// Only literals remain; the flag says whether `null` was among the variants.
    Literals(Vec<(&'c Shape, ContractPath)>, bool),
    Union(Vec<(&'c Shape, ContractPath)>, bool),
}

/// The values a shape accepts for one wire kind.
enum Constraint<'c> {
    Any,
    Values(BTreeSet<Literal>),
    Object(&'c ObjectShape),
}

/// How a union's variants are told apart.
pub(super) struct UnionPlan {
    /// Variant indices per wire kind, in kind order.
    pub(super) groups: Vec<(WireKind, Vec<usize>)>,
    pub(super) discriminant: Option<String>,
    /// The discriminant values of each object variant, by variant index.
    pub(super) tags: HashMap<usize, Vec<Literal>>,
}

impl<'c> Lowerer<'c> {
    pub(super) fn normalize(&mut self, shape: &'c Shape, path: &ContractPath) -> Normalized<'c> {
        let Shape::Union { variants } = shape else {
            return Normalized::Single(shape, path.clone());
        };
        let mut flat = Vec::new();
        flatten(variants, path, &mut flat);
        let has_null = flat.iter().any(|(variant, _)| matches!(variant, Shape::Null));
        let non_null: Vec<_> =
            flat.into_iter().filter(|(variant, _)| !matches!(variant, Shape::Null)).collect();
        match non_null.as_slice() {
            [] => return Normalized::Null,
            [(only, only_path)] => {
                // Null may already be part of a dynamic or nullable named variant.
                return if !has_null || self.is_nullable(only) {
                    Normalized::Single(only, only_path.clone())
                } else {
                    Normalized::Nullable(only, only_path.clone())
                };
            }
            _ => {}
        }
        if let Some((nullable, nullable_path)) =
            non_null.iter().find(|(variant, _)| self.is_nullable(variant))
        {
            let reason = if matches!(nullable, Shape::Dynamic) {
                "an explicitly dynamic variant accepts every value"
            } else {
                "a nullable named type cannot share a union with other variants"
            };
            let message = format!("Union variant `{nullable_path}` overlaps the others: {reason}.");
            self.report(Code::OverlappingUnion, message, path);
            return Normalized::Invalid;
        }
        if non_null.iter().all(|(variant, _)| matches!(variant, Shape::Literal(_))) {
            Normalized::Literals(non_null, has_null)
        } else {
            Normalized::Union(non_null, has_null)
        }
    }

    pub(super) fn is_nullable(&self, shape: &Shape) -> bool {
        match self.contract.resolve(shape) {
            Shape::Null | Shape::Dynamic => true,
            Shape::Union { variants } => variants.iter().any(|variant| self.is_nullable(variant)),
            _ => false,
        }
    }

    /// Declares the enum for a union's non-null variants at `item`.
    pub(super) fn emit_union(
        &mut self,
        variants: &[(&'c Shape, ContractPath)],
        path: &ContractPath,
        item: &ItemPath,
        mut documentation: Vec<String>,
    ) {
        self.scopes.entry(item.clone()).or_insert_with(Scope::members);
        let Some(plan) = self.analyze(variants, path) else {
            return;
        };
        let mut lowered = Vec::new();
        for (index, (shape, variant_path)) in variants.iter().enumerate() {
            let derived = self.default_variant_name(shape, plan.tags.get(&index));
            let name = self.resolve_name(variant_path, derived, "union variant");
            let registration = Registration {
                name: &name,
                kind: NameKind::Variant,
                label: format!("`{variant_path}`"),
                key: Some(variant_path.clone()),
            };
            self.register(item, &registration, Some(variant_path));
            lowered.push(self.lower_variant(shape, variant_path, item, name));
        }
        let branches =
            branches(&plan, variants, &lowered, |shape, kind| self.literal_set(shape, kind));
        if let Some(field) = &plan.discriminant {
            documentation.push(String::new());
            documentation.push(format!("Object variants are selected by their required {} field; unknown values are rejected.", code(field)));
        }
        let declaration = EnumDeclaration { variants: lowered, branches, record_key: false };
        self.insert_item(item, documentation, ItemKind::Enum(declaration));
    }

    fn lower_variant(
        &mut self,
        shape: &'c Shape,
        path: &ContractPath,
        item: &ItemPath,
        name: String,
    ) -> Variant {
        if let Shape::Literal(literal) = shape {
            let documentation = vec![format!("The literal {}.", describe(literal))];
            return Variant { name, documentation, literal: Some(literal.clone()), payload: None };
        }
        let parent = Parent::Owner(item.clone());
        let base = naming::upper_camel(&name).unwrap_or_else(|| name.clone());
        let lowered = self.lower_shape(shape, path, &parent, &base, &Naming::Derived(path.clone()));
        let documentation = vec![format!("The variant at {}.", code(path))];
        Variant { name, documentation, literal: None, payload: Some(lowered.rust_type) }
    }

    /// Proves that at most one variant accepts any wire value, or reports why it cannot.
    fn analyze(
        &mut self,
        variants: &[(&'c Shape, ContractPath)],
        path: &ContractPath,
    ) -> Option<UnionPlan> {
        let mut members: BTreeMap<WireKind, Vec<(usize, Constraint<'c>)>> = BTreeMap::new();
        for (index, (shape, _)) in variants.iter().enumerate() {
            for (kind, constraint) in self.signature(shape) {
                members.entry(kind).or_default().push((index, constraint));
            }
        }
        let mut plan = UnionPlan { groups: Vec::new(), discriminant: None, tags: HashMap::new() };
        for (kind, group) in &members {
            if group.len() > 1 && !self.separate(*kind, group, variants, path, &mut plan) {
                return None;
            }
        }
        plan.groups = members
            .into_iter()
            .map(|(kind, group)| (kind, group.into_iter().map(|(index, _)| index).collect()))
            .collect();
        Some(plan)
    }

    /// Checks that several variants of one wire kind can be told apart, recording a discriminant.
    fn separate(
        &mut self,
        kind: WireKind,
        group: &[(usize, Constraint<'c>)],
        variants: &[(&'c Shape, ContractPath)],
        path: &ContractPath,
        plan: &mut UnionPlan,
    ) -> bool {
        let paths = group
            .iter()
            .map(|(index, _)| format!("`{}`", variants[*index].1))
            .collect::<Vec<_>>()
            .join(", ");
        let reason = match kind {
            WireKind::Boolean | WireKind::String | WireKind::Float64 | WireKind::Int64 => {
                if distinct_literals(group) {
                    return true;
                }
                format!(
                    "overlap on the {} wire kind; only distinct literals of one wire kind can share a union",
                    kind_name(kind)
                )
            }
            WireKind::Object => {
                let objects: Vec<(usize, &ObjectShape)> = group
                    .iter()
                    .filter_map(|(index, constraint)| match constraint {
                        Constraint::Object(object) => Some((*index, *object)),
                        _ => None,
                    })
                    .collect();
                if objects.len() == group.len()
                    && let Some((field, tags)) = self.find_discriminant(&objects)
                {
                    plan.discriminant = Some(field);
                    plan.tags = tags;
                    return true;
                }
                "overlap on the object wire kind. Give each object variant a required literal field with distinct values, such as `kind`, in the backend".to_owned()
            }
            WireKind::Bytes | WireKind::Array => {
                format!("overlap on the {} wire kind and cannot be told apart", kind_name(kind))
            }
        };
        self.report(Code::OverlappingUnion, format!("Union variants {paths} {reason}."), path);
        false
    }

    fn find_discriminant(
        &self,
        objects: &[(usize, &ObjectShape)],
    ) -> Option<(String, HashMap<usize, Vec<Literal>>)> {
        let (_, first) = objects.first()?;
        let candidates =
            first.fields.iter().filter(|field| !field.optional).map(|field| field.name.as_str());
        'candidates: for candidate in candidates {
            let mut seen = BTreeSet::new();
            let mut tags = HashMap::new();
            for (index, object) in objects {
                let field =
                    object.fields.iter().find(|field| field.name == candidate && !field.optional);
                let Some(values) = field.and_then(|field| self.literal_values(&field.shape)) else {
                    continue 'candidates;
                };
                if !seen.is_disjoint(&values) {
                    continue 'candidates;
                }
                seen.extend(values.iter().cloned());
                tags.insert(*index, values.into_iter().collect());
            }
            return Some((candidate.to_owned(), tags));
        }
        None
    }

    fn literal_values(&self, shape: &Shape) -> Option<BTreeSet<Literal>> {
        match self.contract.resolve(shape) {
            Shape::Literal(literal) => Some(BTreeSet::from([literal.clone()])),
            Shape::Union { variants } => {
                let mut values = BTreeSet::new();
                for variant in variants {
                    values.extend(self.literal_values(variant)?);
                }
                (!values.is_empty()).then_some(values)
            }
            _ => None,
        }
    }

    /// The literal values `shape` accepts for `kind`, when it accepts only literals of it.
    fn literal_set(&self, shape: &Shape, kind: WireKind) -> Vec<Literal> {
        match self.signature(shape).remove(&kind) {
            Some(Constraint::Values(values)) => values.into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// The wire kinds a shape accepts, and which values of each.
    fn signature(&self, shape: &'c Shape) -> BTreeMap<WireKind, Constraint<'c>> {
        let single = |kind, constraint| BTreeMap::from([(kind, constraint)]);
        match self.contract.resolve(shape) {
            Shape::String | Shape::Id { .. } => single(WireKind::String, Constraint::Any),
            Shape::Boolean => single(WireKind::Boolean, Constraint::Any),
            Shape::Float64 => single(WireKind::Float64, Constraint::Any),
            Shape::Int64 { .. } => single(WireKind::Int64, Constraint::Any),
            Shape::Bytes => single(WireKind::Bytes, Constraint::Any),
            Shape::Array { .. } | Shape::Tuple { .. } => single(WireKind::Array, Constraint::Any),
            Shape::Record { .. } => single(WireKind::Object, Constraint::Any),
            Shape::Object(object) => single(WireKind::Object, Constraint::Object(object)),
            Shape::Literal(literal) => {
                single(literal_kind(literal), Constraint::Values(BTreeSet::from([literal.clone()])))
            }
            Shape::Null | Shape::Ref { .. } => BTreeMap::new(),
            Shape::Dynamic => ALL_KINDS.iter().map(|kind| (*kind, Constraint::Any)).collect(),
            Shape::Union { variants } => {
                let mut merged = BTreeMap::new();
                for variant in variants {
                    for (kind, constraint) in self.signature(variant) {
                        merge(&mut merged, kind, constraint);
                    }
                }
                merged
            }
        }
    }
}

const ALL_KINDS: [WireKind; 7] = [
    WireKind::Boolean,
    WireKind::String,
    WireKind::Float64,
    WireKind::Int64,
    WireKind::Bytes,
    WireKind::Array,
    WireKind::Object,
];

fn flatten<'c>(
    variants: &'c [Shape],
    path: &ContractPath,
    flat: &mut Vec<(&'c Shape, ContractPath)>,
) {
    for (index, variant) in variants.iter().enumerate() {
        let variant_path = path.member("variants").index(index);
        if let Shape::Union { variants: nested } = variant {
            flatten(nested, &variant_path, flat);
        } else if !flat.iter().any(|(existing, _)| *existing == variant) {
            flat.push((variant, variant_path));
        }
    }
}

fn merge<'c>(
    merged: &mut BTreeMap<WireKind, Constraint<'c>>,
    kind: WireKind,
    constraint: Constraint<'c>,
) {
    let combined = match (merged.remove(&kind), constraint) {
        (None, constraint) => constraint,
        (Some(Constraint::Values(mut existing)), Constraint::Values(added)) => {
            existing.extend(added);
            Constraint::Values(existing)
        }
        _ => Constraint::Any,
    };
    merged.insert(kind, combined);
}

fn distinct_literals(group: &[(usize, Constraint<'_>)]) -> bool {
    let mut seen = BTreeSet::new();
    for (_, constraint) in group {
        let Constraint::Values(values) = constraint else {
            return false;
        };
        if !seen.is_disjoint(values) {
            return false;
        }
        seen.extend(values.iter().cloned());
    }
    true
}

fn literal_kind(literal: &Literal) -> WireKind {
    match literal {
        Literal::String(_) => WireKind::String,
        Literal::Boolean(_) => WireKind::Boolean,
        Literal::Float64(_) => WireKind::Float64,
        Literal::Int64(_) => WireKind::Int64,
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
