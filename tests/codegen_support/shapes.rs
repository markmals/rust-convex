//! Format version 1 contracts written as JSON text, so each test states its input inline.

pub(crate) const EXPORTER_VERSION: &str = "9.8.7-test";
pub(crate) const CONVEX_VERSION: &str = "1.50.0";
pub(crate) const TYPESCRIPT_VERSION: &str = "5.9.3";
pub(crate) const SOURCE_HASH: &str =
    "5e3c0a9f1b7d2e4c6a8b0d2f4e6a8c0b1d3f5e7a9c1b3d5f7e9a1c3b5d7f9e1a";

/// `text` as a JSON string literal.
fn quote(text: &str) -> String {
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            control if control.is_control() => {
                quoted.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

fn kind(name: &str) -> String {
    format!(r#"{{"kind":"{name}"}}"#)
}

fn list(items: impl IntoIterator<Item = String>) -> String {
    items.into_iter().collect::<Vec<_>>().join(",")
}

pub(crate) fn string() -> String {
    kind("string")
}

pub(crate) fn boolean() -> String {
    kind("boolean")
}

pub(crate) fn float64() -> String {
    kind("float64")
}

pub(crate) fn int64() -> String {
    kind("int64")
}

pub(crate) fn bytes() -> String {
    kind("bytes")
}

pub(crate) fn null() -> String {
    kind("null")
}

pub(crate) fn dynamic() -> String {
    kind("dynamic")
}

pub(crate) fn id(table: &str) -> String {
    format!(r#"{{"kind":"id","table":{}}}"#, quote(table))
}

pub(crate) fn array(element: String) -> String {
    format!(r#"{{"element":{element},"kind":"array"}}"#)
}

pub(crate) fn tuple(elements: impl IntoIterator<Item = String>) -> String {
    format!(r#"{{"elements":[{}],"kind":"tuple"}}"#, list(elements))
}

pub(crate) fn record(key: String, value: String) -> String {
    format!(r#"{{"key":{key},"kind":"record","value":{value}}}"#)
}

pub(crate) fn union(variants: impl IntoIterator<Item = String>) -> String {
    format!(r#"{{"kind":"union","variants":[{}]}}"#, list(variants))
}

/// A literal whose `value` is the JSON text `value`.
pub(crate) fn literal(value: &str) -> String {
    format!(r#"{{"kind":"literal","value":{value}}}"#)
}

/// A string literal.
pub(crate) fn text(value: &str) -> String {
    literal(&quote(value))
}

pub(crate) fn reference(name: &str) -> String {
    format!(r#"{{"kind":"ref","name":{}}}"#, quote(name))
}

/// An object shape; pass fields sorted by name, as the exporter writes them.
pub(crate) fn object(fields: impl IntoIterator<Item = String>) -> String {
    format!(r#"{{"fields":[{}],"kind":"object"}}"#, list(fields))
}

pub(crate) fn required(name: &str, shape: String) -> String {
    format!(r#"{{"name":{},"optional":false,"type":{shape}}}"#, quote(name))
}

pub(crate) fn optional(name: &str, shape: String) -> String {
    format!(r#"{{"name":{},"optional":true,"type":{shape}}}"#, quote(name))
}

/// The `_creationTime` and `_id` fields every document of `table` has, sorted first.
pub(crate) fn system_fields(table: &str) -> [String; 2] {
    [required("_creationTime", float64()), required("_id", id(table))]
}

/// A table whose document is an object of the system fields followed by `fields`.
pub(crate) fn table(name: &str, fields: impl IntoIterator<Item = String>) -> String {
    let document = object(system_fields(name).into_iter().chain(fields));
    table_with_document(name, document)
}

pub(crate) fn table_with_document(name: &str, document: String) -> String {
    format!(r#"{{"document":{document},"name":{}}}"#, quote(name))
}

/// A function defined at line `line` of the module's file, `convex/<module>.ts`.
pub(crate) fn function_at(
    kind: &str,
    path: &str,
    arguments: impl IntoIterator<Item = String>,
    result: String,
    line: u32,
) -> String {
    let (module, name) = path.split_once(':').unwrap_or((path, "default"));
    let segments = list(module.split('/').map(quote));
    format!(
        r#"{{"arguments":{},"kind":"{kind}","module":[{segments}],"name":{},"path":{},"result":{result},"source":{{"file":"convex/{module}.ts","line":{line}}},"typeSource":"inferred"}}"#,
        object(arguments),
        quote(name),
        quote(path),
    )
}

pub(crate) fn query(
    path: &str,
    arguments: impl IntoIterator<Item = String>,
    result: String,
) -> String {
    function_at("query", path, arguments, result, 1)
}

pub(crate) fn mutation(
    path: &str,
    arguments: impl IntoIterator<Item = String>,
    result: String,
) -> String {
    function_at("mutation", path, arguments, result, 1)
}

pub(crate) fn action(
    path: &str,
    arguments: impl IntoIterator<Item = String>,
    result: String,
) -> String {
    function_at("action", path, arguments, result, 1)
}

/// A whole format version 1 document. Pass functions sorted by path and tables by name.
#[derive(Debug, Default)]
pub(crate) struct Contract {
    functions: Vec<String>,
    tables: Vec<String>,
    types: Vec<(String, String)>,
}

impl Contract {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn function(mut self, function: String) -> Self {
        self.functions.push(function);
        self
    }

    pub(crate) fn table(mut self, table: String) -> Self {
        self.tables.push(table);
        self
    }

    /// Adds the named type `name`; add them sorted by name.
    pub(crate) fn named(mut self, name: &str, shape: String) -> Self {
        self.types.push((name.to_owned(), shape));
        self
    }

    pub(crate) fn json(&self) -> String {
        let types = list(self.types.iter().map(|(name, shape)| format!("{}:{shape}", quote(name))));
        format!(
            r#"{{"formatVersion":1,"functions":[{}],"provenance":{{"convexVersion":{},"exporterVersion":{},"sourceHash":{},"typescriptVersion":{}}},"tables":[{}],"types":{{{types}}}}}"#,
            self.functions.join(","),
            quote(CONVEX_VERSION),
            quote(EXPORTER_VERSION),
            quote(SOURCE_HASH),
            quote(TYPESCRIPT_VERSION),
            self.tables.join(","),
        )
    }
}

/// A small valid contract: a `trips` table, a query listing trip IDs, and a renaming mutation.
pub(crate) fn sample() -> Contract {
    Contract::new()
        .function(query("trips:list", [], array(id("trips"))))
        .function(mutation(
            "trips:rename",
            [required("name", string()), required("tripId", id("trips"))],
            null(),
        ))
        .table(table("trips", [required("name", string())]))
}
