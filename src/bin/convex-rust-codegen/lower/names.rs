//! Name registration: collisions, reserved names, and `[names]` overrides.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::contract::diagnostic::{Code, Diagnostic};
use crate::contract::path::ContractPath;
use crate::naming;

/// Prelude types generated code names without a path, so no generated type may shadow them.
const PRELUDE_TYPES: [&str; 4] = ["Option", "Result", "String", "Vec"];

/// Rust spellings for generated declarations, keyed by rendered contract path.
#[derive(Debug, Default)]
pub(crate) struct NameOverrides {
    entries: BTreeMap<String, String>,
    used: BTreeSet<String>,
}

impl NameOverrides {
    pub(crate) fn new(entries: BTreeMap<String, String>) -> Self {
        Self { entries, used: BTreeSet::new() }
    }

    /// The override for `path`, marking it used.
    pub(crate) fn take(&mut self, path: &ContractPath) -> Option<String> {
        let key = path.to_string();
        let value = self.entries.get(&key)?.clone();
        self.used.insert(key);
        Some(value)
    }

    /// Diagnostics for overrides that are not usable identifiers.
    pub(crate) fn invalid(&self) -> Vec<Diagnostic> {
        self.entries
            .iter()
            .filter(|(_, value)| {
                // A type's nested-type module is named from the type, so every name needs a
                // letter or digit to survive conversion to snake_case.
                !naming::is_identifier(value)
                    || naming::cannot_be_raw(value)
                    || !value.bytes().any(|byte| byte.is_ascii_alphanumeric())
            })
            .map(|(key, value)| {
                Diagnostic::configuration(
                    Code::InvalidName,
                    format!("The `names` override for `{key}` is `{value}`, which is not a usable Rust identifier."),
                )
            })
            .collect()
    }

    /// Diagnostics for overrides no declaration asked for.
    pub(crate) fn unused(&self) -> Vec<Diagnostic> {
        self.entries
            .keys()
            .filter(|key| !self.used.contains(*key))
            .map(|key| {
                Diagnostic::configuration(
                    Code::UnusedNameOverride,
                    format!("The `names` override `{key}` matches no generated declaration."),
                )
            })
            .collect()
    }
}

/// What a registered name declares, which decides the checks it gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameKind {
    /// A type in a module.
    Type,
    /// A module in a module; shares the namespace with types.
    Module,
    /// A struct field.
    Field,
    /// An enum variant.
    Variant,
}

#[derive(Debug, Clone)]
struct Member {
    label: String,
    key: Option<ContractPath>,
}

/// The names taken in one module, struct, or enum.
#[derive(Debug, Default)]
pub(crate) struct Scope {
    reserved: BTreeSet<String>,
    members: HashMap<String, Member>,
}

impl Scope {
    /// A module scope, which reserves the prelude types plus `extra`.
    pub(crate) fn module(extra: &[&str]) -> Self {
        let reserved = PRELUDE_TYPES.iter().chain(extra).map(|name| (*name).to_owned()).collect();
        Self { reserved, members: HashMap::new() }
    }

    /// A scope for a struct's fields or an enum's variants.
    pub(crate) fn members() -> Self {
        Self::default()
    }
}

/// A name to record in a scope, with what to say if it collides.
pub(crate) struct Registration<'a> {
    pub(crate) name: &'a str,
    pub(crate) kind: NameKind,
    /// Describes the declaration in messages, such as "`functions[events:list]`".
    pub(crate) label: String,
    /// The contract path whose `[names]` override renames this declaration.
    pub(crate) key: Option<ContractPath>,
}

impl Scope {
    /// Records a name, or explains why it cannot be used.
    pub(crate) fn register(
        &mut self,
        registration: &Registration<'_>,
    ) -> Result<(), RegistrationProblem> {
        let name = registration.name;
        let problem = if self.reserved.contains(name) {
            Some(("is reserved in generated code".to_owned(), None))
        } else if registration.kind == NameKind::Type && naming::is_keyword(name) {
            Some(("is a Rust keyword".to_owned(), None))
        } else if naming::cannot_be_raw(name) {
            Some(("cannot be a Rust identifier".to_owned(), None))
        } else {
            self.members
                .get(name)
                .map(|existing| (format!("collides with {}", existing.label), existing.key.clone()))
        };
        if let Some((reason, other_key)) = problem {
            return Err(RegistrationProblem { reason, other_key });
        }
        let member = Member { label: registration.label.clone(), key: registration.key.clone() };
        self.members.insert(name.to_owned(), member);
        Ok(())
    }
}

/// Why a name could not be registered.
pub(crate) struct RegistrationProblem {
    pub(crate) reason: String,
    /// The override key of the declaration it collided with.
    pub(crate) other_key: Option<ContractPath>,
}
