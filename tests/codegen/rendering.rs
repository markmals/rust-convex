//! Spot checks of the generated module's layout, types, presence, and names.

use crate::support::generate;
use crate::support::shapes::{
    CONVEX_VERSION, Contract, EXPORTER_VERSION, SOURCE_HASH, TYPESCRIPT_VERSION, action, array,
    boolean, bytes, dynamic, float64, id, int64, literal, mutation, null, object, optional, query,
    record, reference, required, string, system_fields, table_with_document, text, tuple, union,
};

const RUSTFMT_SKIP: &str = "#![cfg_attr(rustfmt, rustfmt::skip)]";

/// A contract covering each spot check, generated without overrides.
fn module() -> String {
    let [creation_time, trip_id] = system_fields("trips");
    let trip = object([
        required("HTTPServer", object([required("port", float64())])),
        creation_time,
        trip_id,
        required("name", string()),
        optional("photo", id("_storage")),
    ]);
    let nullable_string = || union([string(), null()]);
    let contract = Contract::new()
        .function(query(
            "admin/users:list",
            [
                required("HTTP_STATUS", float64()),
                required("URL", string()),
                required("calendarExternalId", string()),
            ],
            null(),
        ))
        .function(query("auth:isAuthenticated", [], boolean()))
        .function(query(
            "events:list",
            [
                optional("2fa", string()),
                required("cursor", nullable_string()),
                optional("limit", float64()),
                optional("note", nullable_string()),
                required("status", union([text("planned"), text("done")])),
                required("tripId", id("trips")),
                optional("type", string()),
            ],
            union([object([required("ok", boolean())]), null()]),
        ))
        .function(mutation("events:remove", [required("eventId", string())], null()))
        .function(action(
            "servers:startHTTPServer",
            [required(
                "mode",
                union([
                    text("noSession"),
                    literal("true"),
                    literal("1.5"),
                    literal(r#"{"$integer":"/v////////8="}"#),
                ]),
            )],
            string(),
        ))
        .table(table_with_document("trips", reference("tables/trips")))
        .named("tables/trips", trip);
    generate(&contract.json()).module()
}

/// A query whose arguments and union results cover the type mapping.
fn shapes_module() -> String {
    let kinded =
        |kind: &str, field: &str| object([required("kind", text(kind)), required(field, string())]);
    let contract = Contract::new()
        .function(query(
            "shapes:all",
            [
                required("blob", bytes()),
                required("count", int64()),
                optional("extra", dynamic()),
                required("pair", tuple([float64(), string()])),
                required("scores", record(string(), float64())),
                required("single", tuple([float64()])),
                required("tags", array(string())),
                required("value", dynamic()),
            ],
            union([kinded("note", "text"), kinded("visit", "place")]),
        ))
        .function(query("shapes:either", [], union([string(), float64()])))
        .function(query("shapes:named", [], union([reference("Point"), string()])))
        .named("Point", object([required("x", float64())]));
    crate::support::generate(&contract.json()).module()
}

fn assert_contains(module: &str, expected: &str) {
    assert!(module.contains(expected), "the module lacks `{expected}`:\n{module}");
}

/// The declaration that starts with `declaration`, through its closing brace.
fn body_of<'a>(module: &'a str, declaration: &str) -> &'a str {
    let start = module.find(declaration).unwrap_or_else(|| panic!("no `{declaration}`:\n{module}"));
    let rest = &module[start..];
    let mut end = 0;
    for line in rest.split_inclusive('\n') {
        end += line.len();
        if line.trim() == "}" {
            break;
        }
    }
    &rest[..end]
}

/// The derive list on the declaration that starts with `declaration`.
fn derives_of<'a>(module: &'a str, declaration: &str) -> Vec<&'a str> {
    let start = module.find(declaration).unwrap_or_else(|| panic!("no `{declaration}`:\n{module}"));
    let derive = module[..start].rfind("#[derive(").expect("a derive precedes the declaration");
    let list = &module[derive + "#[derive(".len()..];
    let end = list.find(")]").expect("the derive list closes");
    list[..end].split(',').map(str::trim).collect()
}

#[test]
fn the_header_records_provenance_and_turns_rustfmt_off() {
    let module = module();

    let (header, _) = module.split_once(RUSTFMT_SKIP).expect("the module turns rustfmt off");
    assert!(!header.is_empty() && header.lines().all(|line| line.starts_with("//")), "{header}");
    for value in [EXPORTER_VERSION, CONVEX_VERSION, TYPESCRIPT_VERSION, SOURCE_HASH] {
        assert!(header.contains(value), "the header lacks `{value}`:\n{header}");
    }
}

#[test]
fn tables_get_marker_types() {
    let module = module();

    assert_contains(&module, "pub mod tables {");
    assert_contains(&module, "pub enum Trips {}");
    assert_contains(&module, "impl ::rust_convex::Table for Trips {");
    assert_contains(&module, "const NAME: &'static str = \"trips\";");
    assert_contains(&module, "pub enum Storage {}");
    assert_contains(&module, "impl ::rust_convex::Table for Storage {");
    assert_contains(&module, "const NAME: &'static str = \"_storage\";");
}

#[test]
fn named_types_and_documents_use_relative_paths() {
    let module = module();

    assert_contains(&module, "pub mod types {");
    assert_contains(&module, "pub struct TablesTrips {");
    assert_contains(&module, "pub type Document = super::super::types::TablesTrips;");
    assert_contains(&module, "pub id: ::rust_convex::Id<super::tables::Trips>");
    assert_contains(&module, "pub creation_time: f64");
    assert_contains(&module, "pub photo: Option<::rust_convex::Id<super::tables::Storage>>");
    assert!(!module.contains("crate::"), "a reference is not relative:\n{module}");
}

#[test]
fn every_reference_to_the_library_is_absolute() {
    let module = module();

    for (index, _) in module.match_indices("rust_convex::") {
        assert!(
            module[..index].ends_with("::"),
            "`rust_convex::` at byte {index} is not written `::rust_convex::`"
        );
    }
}

#[test]
fn a_query_becomes_a_request_struct() {
    let module = module();

    assert_contains(&module, "pub mod events {");
    assert_contains(&module, "pub struct List {");
    assert_contains(&module, "impl ::rust_convex::Request for List {");
    assert_contains(&module, "const PATH: &'static str = \"events:list\";");
    assert_contains(&module, "impl ::rust_convex::QueryRequest for List {}");
    assert!(!module.contains("MutationRequest for List"), "{module}");
    assert!(!module.contains("ActionRequest for List"), "{module}");
    let derives = derives_of(&module, "pub struct List {");
    for derive in ["Debug", "Clone", "PartialEq"] {
        assert!(derives.contains(&derive), "List derives {derives:?}");
    }
}

#[test]
fn arguments_keep_presence() {
    let module = module();

    assert_contains(&module, "pub cursor: Option<String>");
    assert_contains(&module, "pub limit: Option<f64>");
    assert_contains(&module, "pub note: ::rust_convex::Field<Option<String>>");
    assert_contains(&module, "pub trip_id: ::rust_convex::Id<super::tables::Trips>");
    assert_contains(&module, "object.required(\"cursor\"");
    assert_contains(&module, "object.optional(\"limit\"");
    assert_contains(&module, "object.field(\"note\"");
    assert_contains(&module, "object.required(\"tripId\"");
}

#[test]
fn names_follow_rust_conventions_and_keep_wire_keys() {
    let module = module();

    assert_contains(&module, "pub r#type: Option<String>");
    assert_contains(&module, "object.optional(\"type\"");
    assert_contains(&module, "pub _2fa: Option<String>");
    assert_contains(&module, "object.optional(\"2fa\"");
    assert_contains(&module, "pub http_server: ");
    assert_contains(&module, "pub struct HttpServer {");
    assert_contains(&module, "pub mod tables_trips {");
    assert_contains(&module, "pub struct StartHttpServer {");
    assert_contains(&module, "const PATH: &'static str = \"servers:startHTTPServer\";");
    assert_contains(&module, "pub mod start_http_server {");
    assert_contains(&module, "pub http_status: f64");
    assert_contains(&module, "pub url: String");
    assert_contains(&module, "pub calendar_external_id: String");
    assert_contains(&module, "object.required(\"calendarExternalId\"");
}

#[test]
fn module_paths_become_nested_modules() {
    let module = module();

    let admin = body_of(&module, "pub mod admin {");
    assert!(admin.contains("pub mod users {"), "{admin}");
    let users = &module[module.find("pub mod users {").expect("admin::users")..];
    assert!(users.contains("pub struct List {"), "{users}");
    assert!(users.contains("const PATH: &'static str = \"admin/users:list\";"), "{users}");
}

#[test]
fn results_become_output_types() {
    let module = module();

    assert_contains(&module, "pub type Output = Option<OutputValue>;");
    assert_contains(&module, "pub struct OutputValue {");
    assert_contains(&module, "pub type Output = ();");
    assert_contains(&module, "pub type Output = bool;");
    assert_contains(&module, "pub type Output = String;");
}

#[test]
fn a_request_without_arguments_is_a_unit_struct() {
    let module = module();

    assert_contains(&module, "pub struct IsAuthenticated;");
    assert_contains(&module, "const PATH: &'static str = \"auth:isAuthenticated\";");
    assert_contains(&module, "impl ::rust_convex::QueryRequest for IsAuthenticated {}");
}

#[test]
fn mutations_and_actions_implement_their_kind() {
    let module = module();

    assert_contains(&module, "pub struct Remove {");
    assert_contains(&module, "impl ::rust_convex::MutationRequest for Remove {}");
    assert_contains(&module, "impl ::rust_convex::ActionRequest for StartHttpServer {}");
}

#[test]
fn a_literal_union_becomes_an_ordered_fieldless_enum() {
    let module = module();

    assert_contains(&module, "pub status: list::Status");
    assert_contains(&module, "pub enum Status {");
    let derives = derives_of(&module, "pub enum Status {");
    for derive in ["Debug", "Clone", "Copy", "PartialEq", "Eq", "Hash", "PartialOrd", "Ord"] {
        assert!(derives.contains(&derive), "Status derives {derives:?}");
    }
    let body = body_of(&module, "pub enum Status {");
    for variant in ["Planned,", "Done,"] {
        assert!(body.contains(variant), "Status lacks `{variant}`:\n{body}");
    }
}

#[test]
fn contract_shapes_map_to_rust_types() {
    let module = shapes_module();

    assert_contains(&module, "pub blob: Vec<u8>");
    assert_contains(&module, "pub count: i64");
    assert_contains(&module, "pub extra: ::rust_convex::Field<::rust_convex::Value>");
    assert_contains(&module, "pub pair: (f64, String)");
    assert_contains(&module, "BTreeMap<String, f64>");
    assert_contains(&module, "pub single: (f64,)");
    assert_contains(&module, "pub tags: Vec<String>");
    assert_contains(&module, "pub value: ::rust_convex::Value");
}

#[test]
fn union_variants_are_named_by_discriminant_kind_or_named_type() {
    let module = shapes_module();

    let discriminated = body_of(&module, "pub enum Output {");
    assert!(discriminated.contains("Note("), "{discriminated}");
    assert!(discriminated.contains("Visit("), "{discriminated}");
    let start = module.find("pub mod either {").expect("the module of shapes:either");
    let either = body_of(&module[start..], "pub enum Output {");
    assert!(either.contains("String(String)"), "{either}");
    assert!(either.contains("Float64(f64)"), "{either}");
    let start = module.find("pub mod named {").expect("the module of shapes:named");
    let named = body_of(&module[start..], "pub enum Output {");
    assert!(named.contains("Point("), "{named}");
    assert!(named.contains("String(String)"), "{named}");
}

#[test]
fn a_discriminant_field_is_a_defaulted_single_literal_enum() {
    let module = shapes_module();

    let derives = derives_of(&module, "pub enum Kind {");
    assert!(derives.contains(&"Default"), "Kind derives {derives:?}");
}

#[test]
fn literal_variants_are_named_from_their_values() {
    let module = module();

    let body = body_of(&module, "pub enum Mode {");
    for variant in ["NoSession,", "True,", "Number1_5,", "IntegerMinus2,"] {
        assert!(body.contains(variant), "Mode lacks `{variant}`:\n{body}");
    }
}
