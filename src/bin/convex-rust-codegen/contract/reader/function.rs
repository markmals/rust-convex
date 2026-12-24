use super::Reader;
use crate::contract::diagnostic::Code;
use crate::contract::path::ContractPath;
use crate::contract::{Function, FunctionKind, ObjectShape, Shape, SourceLocation, TypeSource};
use crate::json::{JsonValue, Number};

const FUNCTION_KEYS: &[&str] =
    &["arguments", "kind", "module", "name", "path", "result", "source", "typeSource"];
const FUNCTION_REQUIRED_KEYS: &[&str] =
    &["arguments", "kind", "module", "name", "path", "result", "typeSource"];
const SOURCE_KEYS: &[&str] = &["file", "line"];
const FUNCTION_KINDS: &[(&str, FunctionKind)] = &[
    ("query", FunctionKind::Query),
    ("mutation", FunctionKind::Mutation),
    ("action", FunctionKind::Action),
];
const TYPE_SOURCES: &[(&str, TypeSource)] = &[
    ("inferred", TypeSource::Inferred),
    ("validator", TypeSource::Validator),
    ("dynamic", TypeSource::Dynamic),
];

impl Reader {
    pub(super) fn read_functions(&mut self, node: &JsonValue) -> Vec<Function> {
        let JsonValue::Array(elements) = node else {
            self.report_kind_mismatch("`functions` to be an array", node, "functions");
            return Vec::new();
        };
        let mut functions = Vec::with_capacity(elements.len());
        for (index, element) in elements.iter().enumerate() {
            functions.extend(self.read_function(element, index));
            self.source = None;
        }
        functions
    }

    /// Reads one function. Once its `source` is read, every later diagnostic in the function
    /// carries it.
    fn read_function(&mut self, node: &JsonValue, index: usize) -> Option<Function> {
        let path = node.member("path").and_then(JsonValue::as_str).map_or_else(
            || ContractPath::root().member("functions").index(index),
            ContractPath::function,
        );
        let members = self.object_members(node, &path, FUNCTION_KEYS, FUNCTION_REQUIRED_KEYS)?;
        let source_member = members.get("source");
        let source = source_member.and_then(|node| self.read_source(node, path.member("source")));
        let source_is_valid = source_member.is_none() || source.is_some();
        self.source.clone_from(&source);
        let address =
            members.get("path").and_then(|node| self.non_empty_string(node, path.member("path")));
        let module =
            members.get("module").and_then(|node| self.read_module(node, path.member("module")));
        let name =
            members.get("name").and_then(|node| self.non_empty_string(node, path.member("name")));
        let kind = members
            .get("kind")
            .and_then(|node| self.enumeration(node, path.member("kind"), FUNCTION_KINDS));
        let type_source = members
            .get("typeSource")
            .and_then(|node| self.enumeration(node, path.member("typeSource"), TYPE_SOURCES));
        let arguments = members
            .get("arguments")
            .and_then(|node| self.read_arguments(node, path.member("arguments")));
        let result =
            members.get("result").and_then(|node| self.read_shape(node, &path.member("result")));
        let (address, module, name) = (address?, module?, name?);
        if !self.address_matches(&address, &module, &name, &path) {
            return None;
        }
        let function = Function {
            path: address,
            module,
            name,
            kind: kind?,
            arguments: arguments?,
            result: result?,
            type_source: type_source?,
            source,
        };
        source_is_valid.then_some(function)
    }

    /// Requires the path Convex derives from the module and export name: `<module>:<name>`, or
    /// just `<module>` for a default export. Generated requests are placed by module and name but
    /// call the path, so the two must agree.
    fn address_matches(
        &mut self,
        address: &str,
        module: &[String],
        name: &str,
        path: &ContractPath,
    ) -> bool {
        if module.is_empty() {
            self.report(
                Code::InvalidValue,
                "A function must belong to a module.",
                path.member("module"),
            );
            return false;
        }
        let module_path = module.join("/");
        let expected =
            if name == "default" { module_path } else { format!("{module_path}:{name}") };
        if address == expected {
            return true;
        }
        let message = format!(
            "The path does not match the function's module and name; expected `{expected}`."
        );
        self.report(Code::InvalidValue, message, path.member("path"));
        false
    }

    fn read_arguments(&mut self, node: &JsonValue, path: ContractPath) -> Option<ObjectShape> {
        match self.read_shape(node, &path)? {
            Shape::Object(object) => Some(object),
            _ => {
                let message = "Function arguments must be an object shape.";
                self.report(Code::InvalidValue, message, path);
                None
            }
        }
    }

    /// Module path segments; stops at the first invalid segment.
    fn read_module(&mut self, node: &JsonValue, path: ContractPath) -> Option<Vec<String>> {
        let JsonValue::Array(elements) = node else {
            let message = "Expected an array of module path segments.";
            self.report(Code::InvalidValue, message, path);
            return None;
        };
        elements
            .iter()
            .enumerate()
            .map(|(index, segment)| self.non_empty_string(segment, path.index(index)))
            .collect()
    }

    fn read_source(&mut self, node: &JsonValue, path: ContractPath) -> Option<SourceLocation> {
        let members = self.object_members(node, &path, SOURCE_KEYS, SOURCE_KEYS)?;
        let mut file =
            members.get("file").and_then(|node| self.non_empty_string(node, path.member("file")));
        if file.as_deref().is_some_and(|file| file.starts_with('/') || file.contains('\\')) {
            let message = "Source files must be repository-relative paths.";
            self.report(Code::InvalidValue, message, path.member("file"));
            file = None;
        }
        let line = match members.get("line").copied() {
            Some(JsonValue::Number(Number::Unsigned(line @ 1..))) => Some(*line),
            Some(_) => {
                self.report(
                    Code::InvalidValue,
                    "Expected a one-based line number.",
                    path.member("line"),
                );
                None
            }
            None => None,
        };
        Some(SourceLocation { file: file?, line: line? })
    }
}
