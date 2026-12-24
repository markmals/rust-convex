//! Builders for small contract documents, shared by the reader and validation tests.

use crate::contract::diagnostic::{Code, Diagnostic};
use crate::contract::{Contract, read};

pub(crate) const STRING: &str = r#"{"kind": "string"}"#;
pub(crate) const FLOAT64: &str = r#"{"kind": "float64"}"#;
pub(crate) const NULL: &str = r#"{"kind": "null"}"#;
pub(crate) const DYNAMIC: &str = r#"{"kind": "dynamic"}"#;

/// A complete document; each type is a `(name, shape)` pair, so names may repeat.
pub(crate) fn document(
    functions: &[String],
    tables: &[String],
    types: &[(&str, String)],
) -> String {
    let types: Vec<String> =
        types.iter().map(|(name, shape)| format!("{name:?}: {shape}")).collect();
    format!(
        r#"{{
          "formatVersion": 1,
          "provenance": {{
            "exporterVersion": "test",
            "convexVersion": "1.50.0",
            "typescriptVersion": "5.9.3",
            "sourceHash": "{hash}"
          }},
          "functions": [{functions}],
          "tables": [{tables}],
          "types": {{{types}}}
        }}"#,
        hash = "ab".repeat(32),
        functions = functions.join(", "),
        tables = tables.join(", "),
        types = types.join(", "),
    )
}

/// A query whose module and name derive from its Convex address, such as `admin/users:list`.
pub(crate) fn function(path: &str, arguments: &[String], result: &str) -> String {
    function_with_members(path, arguments, result, "")
}

/// A query recording its backend source at `convex/<module>.ts:7`.
pub(crate) fn function_with_source(path: &str, arguments: &[String], result: &str) -> String {
    let (module, _) = path.split_once(':').unwrap_or((path, "default"));
    let source = format!(r#", "source": {{"file": "convex/{module}.ts", "line": 7}}"#);
    function_with_members(path, arguments, result, &source)
}

/// A query with extra raw members appended after the required ones (each starting with `, `).
pub(crate) fn function_with_members(
    path: &str,
    arguments: &[String],
    result: &str,
    extra: &str,
) -> String {
    let (module, name) = path.split_once(':').unwrap_or((path, "default"));
    let module: Vec<String> = module.split('/').map(|segment| format!("{segment:?}")).collect();
    format!(
        r#"{{"path": {path:?}, "module": [{module}], "name": {name:?}, "kind": "query", "arguments": {arguments}, "result": {result}, "typeSource": "inferred"{extra}}}"#,
        module = module.join(", "),
        arguments = object(arguments),
    )
}

/// A table whose document is exactly its system fields.
pub(crate) fn table(name: &str) -> String {
    let document = object(&[field("_id", &id(name)), field("_creationTime", FLOAT64)]);
    table_with_document(name, &document)
}

pub(crate) fn table_with_document(name: &str, document: &str) -> String {
    format!(r#"{{"name": {name:?}, "document": {document}}}"#)
}

pub(crate) fn field(name: &str, shape: &str) -> String {
    format!(r#"{{"name": {name:?}, "type": {shape}, "optional": false}}"#)
}

pub(crate) fn optional_field(name: &str, shape: &str) -> String {
    format!(r#"{{"name": {name:?}, "type": {shape}, "optional": true}}"#)
}

pub(crate) fn object(fields: &[String]) -> String {
    format!(r#"{{"kind": "object", "fields": [{}]}}"#, fields.join(", "))
}

pub(crate) fn union(variants: &[&str]) -> String {
    format!(r#"{{"kind": "union", "variants": [{}]}}"#, variants.join(", "))
}

pub(crate) fn id(table: &str) -> String {
    format!(r#"{{"kind": "id", "table": {table:?}}}"#)
}

pub(crate) fn reference(name: &str) -> String {
    format!(r#"{{"kind": "ref", "name": {name:?}}}"#)
}

pub(crate) fn record(key: &str, value: &str) -> String {
    format!(r#"{{"kind": "record", "key": {key}, "value": {value}}}"#)
}

pub(crate) fn literal(value: &str) -> String {
    format!(r#"{{"kind": "literal", "value": {value}}}"#)
}

/// A document with one query, `q:f`, returning `result`.
pub(crate) fn returning(result: &str) -> String {
    document(&[function("q:f", &[], result)], &[], &[])
}

pub(crate) fn read_valid(json: &str) -> Contract {
    match read(json.as_bytes()) {
        Ok(contract) => contract,
        Err(diagnostics) => panic!("expected a valid contract, found {diagnostics:#?}"),
    }
}

pub(crate) fn read_invalid(json: &str) -> Vec<Diagnostic> {
    match read(json.as_bytes()) {
        Ok(contract) => panic!("expected diagnostics, read {contract:#?}"),
        Err(diagnostics) => diagnostics,
    }
}

/// Each diagnostic's code and rendered path (empty without one), in report order.
pub(crate) fn failures(json: &str) -> Vec<(Code, String)> {
    read_invalid(json)
        .iter()
        .map(|diagnostic| {
            let path = diagnostic.path.as_ref().map(ToString::to_string).unwrap_or_default();
            (diagnostic.code, path)
        })
        .collect()
}

/// The single diagnostic `json` produces.
pub(crate) fn only_failure(json: &str) -> Diagnostic {
    let mut diagnostics = read_invalid(json);
    assert_eq!(diagnostics.len(), 1, "expected one diagnostic, found {diagnostics:#?}");
    diagnostics.remove(0)
}

/// Asserts that `json` fails with exactly one diagnostic, with this code and rendered path.
pub(crate) fn assert_only_failure(json: &str, code: Code, path: &str) {
    assert_eq!(failures(json), [(code, path.to_owned())], "{json}");
}
