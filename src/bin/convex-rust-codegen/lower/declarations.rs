//! Declaring generated items and modules, and registering their names.

use super::Lowerer;
use super::names::{NameKind, Registration, Scope};
use crate::contract::diagnostic::{Code, Diagnostic};
use crate::contract::path::ContractPath;
use crate::model::{Item, ItemKind, ItemPath, Module};
use crate::naming;

impl Lowerer<'_> {
    /// Registers a type name in a module and returns its item path.
    pub(super) fn declare_type(
        &mut self,
        module: &[String],
        name: &str,
        origin: &ContractPath,
        label: String,
    ) -> ItemPath {
        let key = Some(origin.clone());
        self.register(
            module,
            &Registration { name, kind: NameKind::Type, label, key },
            Some(origin),
        );
        let mut item = module.to_vec();
        item.push(name.to_owned());
        self.item_keys.insert(item.clone(), origin.clone());
        item
    }

    /// The module holding the types nested in `owner`, declaring it on first use.
    pub(super) fn nested_module(&mut self, owner: &ItemPath, origin: &ContractPath) -> Vec<String> {
        let (owner_name, parent) =
            owner.split_last().map_or(("", &[][..]), |(name, parent)| (name.as_str(), parent));
        // Overrides and derived names always hold a letter or digit, so the fallback is unused.
        let name =
            naming::snake_case(owner_name).unwrap_or_else(|| owner_name.to_ascii_lowercase());
        let mut module = parent.to_vec();
        module.push(naming::escaped(&name));
        if self.nested_owners.get(&module) == Some(owner) {
            return module;
        }
        // Registering reports a backend module path or another declaration that already took the
        // name; generation stops there, so the shared module is never rendered. Renaming the owner
        // renames the module, so the owner's override key is the fix to suggest.
        let label = format!("the module of types nested in `{owner_name}`");
        let key = self.item_keys.get(owner).cloned();
        self.register(
            parent,
            &Registration { name: &name, kind: NameKind::Module, label, key },
            Some(origin),
        );
        self.nested_owners.insert(module.clone(), owner.clone());
        if !self.scopes.contains_key(&module) {
            self.scopes.insert(module.clone(), Scope::module(&[]));
            self.module_mut(&module).documentation =
                vec![format!("Types nested in `{owner_name}`.")];
        }
        module
    }

    pub(super) fn register(
        &mut self,
        scope: &[String],
        registration: &Registration<'_>,
        origin: Option<&ContractPath>,
    ) {
        let outcome = self.scopes.entry(scope.to_vec()).or_default().register(registration);
        let Err(problem) = outcome else {
            return;
        };
        let keys: Vec<String> = [registration.key.as_ref(), problem.other_key.as_ref()]
            .into_iter()
            .flatten()
            .map(|key| format!("`{key}`"))
            .collect();
        let fix = if keys.is_empty() {
            "rename the backend declaration".to_owned()
        } else {
            format!("add a `names` override for {}", keys.join(" or "))
        };
        let location = if scope.is_empty() {
            "the generated root".to_owned()
        } else {
            format!("`{}`", scope.join("::"))
        };
        let message = format!(
            "The Rust name `{}` for {} in {location} {}; {fix}.",
            registration.name, registration.label, problem.reason
        );
        let path = origin.cloned().or_else(|| registration.key.clone());
        self.diagnostics.push(
            Diagnostic::contract(Code::NameCollision, message, path)
                .with_source(self.source.clone()),
        );
    }

    /// The override for `path`, else the derived name, else a reported placeholder.
    pub(super) fn resolve_name(
        &mut self,
        path: &ContractPath,
        derived: Option<String>,
        what: &str,
    ) -> String {
        if let Some(name) = self.overrides.take(path) {
            return name;
        }
        derived.unwrap_or_else(|| self.unnameable(path, what))
    }

    pub(super) fn unnameable(&mut self, path: &ContractPath, what: &str) -> String {
        self.report(Code::Unnameable, format!("Cannot derive a Rust identifier for this {what}; add a `names` override for `{path}`."), path);
        "Unnameable".to_owned()
    }

    pub(super) fn report(&mut self, code: Code, message: String, path: &ContractPath) {
        self.diagnostics.push(
            Diagnostic::contract(code, message, Some(path.clone()))
                .with_source(self.source.clone()),
        );
    }

    pub(super) fn insert_item(
        &mut self,
        path: &ItemPath,
        documentation: Vec<String>,
        kind: ItemKind,
    ) {
        let Some((name, module)) = path.split_last() else {
            return;
        };
        self.module_mut(module).items.insert(name.clone(), Item { documentation, kind });
    }

    pub(super) fn module_mut(&mut self, path: &[String]) -> &mut Module {
        let mut module = &mut self.root;
        for segment in path {
            module = module.modules.entry(segment.clone()).or_default();
        }
        module
    }

    pub(super) fn item_mut(&mut self, path: &ItemPath) -> Option<&mut Item> {
        let (name, module) = path.split_last()?;
        self.module_mut(module).items.get_mut(name)
    }
}
