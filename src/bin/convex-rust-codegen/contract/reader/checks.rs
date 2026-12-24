//! Member and value checks shared by every part of the reader.

use std::collections::BTreeMap;

use super::Reader;
use crate::contract::diagnostic::{Code, Diagnostic};
use crate::contract::path::ContractPath;
use crate::json::JsonValue;

/// An object's members by name, after checking them against the format.
pub(super) type Members<'a> = BTreeMap<&'a str, &'a JsonValue>;

impl Reader {
    /// An object's members, reporting unexpected, duplicate, and missing members.
    pub(super) fn object_members<'a>(
        &mut self,
        node: &'a JsonValue,
        path: &ContractPath,
        allowed: &[&str],
        required: &[&str],
    ) -> Option<Members<'a>> {
        let JsonValue::Object(entries) = node else {
            let message = format!("Expected an object, found {}.", node.kind_description());
            self.report(Code::InvalidValue, message, path.clone());
            return None;
        };
        let mut members = Members::new();
        let mut valid = true;
        for (key, value) in entries {
            let problem = if !allowed.contains(&key.as_str()) {
                Some((Code::UnexpectedKey, format!("Unexpected member `{key}`.")))
            } else if members.insert(key, value).is_some() {
                Some((Code::DuplicateKey, format!("The member `{key}` appears more than once.")))
            } else {
                None
            };
            if let Some((code, message)) = problem {
                self.report(code, message, path.clone());
                valid = false;
            }
        }
        for key in required.iter().filter(|key| !members.contains_key(*key)) {
            self.report(
                Code::MissingKey,
                format!("Missing required member `{key}`."),
                path.clone(),
            );
            valid = false;
        }
        valid.then_some(members)
    }

    pub(super) fn non_empty_string(
        &mut self,
        node: &JsonValue,
        path: ContractPath,
    ) -> Option<String> {
        match node {
            JsonValue::String(text) if !text.is_empty() => Some(text.clone()),
            _ => {
                self.report(Code::InvalidValue, "Expected a nonempty string.", path);
                None
            }
        }
    }

    /// The value whose spelling `node` is, reporting the allowed spellings otherwise.
    pub(super) fn enumeration<T: Copy>(
        &mut self,
        node: &JsonValue,
        path: ContractPath,
        cases: &[(&str, T)],
    ) -> Option<T> {
        let spelling = node.as_str();
        let found = cases.iter().find(|(name, _)| Some(*name) == spelling).map(|(_, value)| *value);
        if found.is_none() {
            let allowed: Vec<String> = cases.iter().map(|(name, _)| format!("`{name}`")).collect();
            let message = format!("Expected one of {}.", allowed.join(", "));
            self.report(Code::InvalidValue, message, path);
        }
        found
    }

    /// Reports a top-level member of the wrong JSON type, such as `tables` that is not an array.
    pub(super) fn report_kind_mismatch(
        &mut self,
        expected: &str,
        node: &JsonValue,
        member: &'static str,
    ) {
        let message = format!("Expected {expected}, found {}.", node.kind_description());
        self.report(Code::InvalidValue, message, ContractPath::root().member(member));
    }

    /// Records a problem, attributed to the function being read; the root path renders as none.
    pub(super) fn report(&mut self, code: Code, message: impl Into<String>, path: ContractPath) {
        let path = (path != ContractPath::root()).then_some(path);
        let diagnostic = Diagnostic::contract(code, message, path).with_source(self.source.clone());
        self.diagnostics.push(diagnostic);
    }
}
