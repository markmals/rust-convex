use crate::contract::SourceLocation;
use crate::contract::diagnostic::Code;
use crate::contract::reader::test_support::{
    DYNAMIC, FLOAT64, NULL, STRING, assert_only_failure, document, failures, field, function,
    function_with_source, id, literal, object, only_failure, optional_field, read_invalid,
    read_valid, record, reference, returning, table, table_with_document, union,
};

fn with_types(result: &str, types: &[(&str, String)]) -> String {
    document(&[function("q:f", &[], result)], &[], types)
}

#[test]
fn references_must_name_a_type_at_any_depth() {
    let missing = reference("Missing");
    let cases = [
        (missing.clone(), "functions[q:f].result"),
        (format!(r#"{{"kind": "array", "element": {missing}}}"#), "functions[q:f].result.element"),
        (union(&[NULL, &missing]), "functions[q:f].result.variants[1]"),
        (record(STRING, &missing), "functions[q:f].result.value"),
        (
            format!(r#"{{"kind": "tuple", "elements": [{missing}]}}"#),
            "functions[q:f].result.elements[0]",
        ),
        (object(&[field("x", &missing)]), "functions[q:f].result[x]"),
    ];
    for (result, path) in cases {
        assert_only_failure(&returning(&result), Code::DanglingReference, path);
    }
}

#[test]
fn semantic_errors_inside_a_function_carry_its_source() {
    let json = document(
        &[function_with_source("events:list", &[field("x", &reference("Gone"))], NULL)],
        &[],
        &[],
    );
    let diagnostic = only_failure(&json);
    assert_eq!(diagnostic.code, Code::DanglingReference);
    assert_eq!(
        diagnostic.source,
        Some(SourceLocation { file: "convex/events.ts".to_owned(), line: 7 })
    );
    assert_eq!(
        diagnostic.to_string(),
        "functions[events:list].arguments[x]: The reference names undefined type `Gone`. (defined at convex/events.ts:7)"
    );
}

#[test]
fn ids_must_name_a_declared_table_or_storage() {
    assert_only_failure(&returning(&id("ghosts")), Code::UnknownTable, "functions[q:f].result");
    let storage = document(&[function("q:f", &[], &id("_storage"))], &[], &[]);
    read_valid(&storage);
    let declared = document(&[function("q:f", &[], &id("trips"))], &[table("trips")], &[]);
    read_valid(&declared);
    let in_type = document(&[], &[], &[("T", id("ghosts"))]);
    assert_only_failure(&in_type, Code::UnknownTable, "types[T]");
}

#[test]
fn function_paths_must_be_unique() {
    let json = document(&[function("q:f", &[], NULL), function("q:f", &[], STRING)], &[], &[]);
    assert_only_failure(&json, Code::DuplicateFunction, "functions[q:f]");
}

#[test]
fn table_names_must_be_unique() {
    let json = document(&[], &[table("trips"), table("trips")], &[]);
    assert_only_failure(&json, Code::DuplicateTable, "tables[trips]");
}

#[test]
fn recursive_named_types_are_reported_once_per_cycle() {
    let types = [
        ("B", object(&[optional_field("next", &reference("A"))])),
        ("A", union(&[NULL, &reference("B")])),
        ("Self", format!(r#"{{"kind": "array", "element": {}}}"#, reference("Self"))),
        ("Leaf", reference("A")),
        ("Plain", STRING.to_owned()),
    ];
    let diagnostics = read_invalid(&with_types(&reference("Leaf"), &types));
    let reported: Vec<(Code, String, &str)> = diagnostics
        .iter()
        .map(|diagnostic| {
            let path = diagnostic.path.as_ref().map(ToString::to_string).unwrap_or_default();
            (diagnostic.code, path, diagnostic.message.as_str())
        })
        .collect();
    assert_eq!(
        reported,
        [
            (
                Code::RecursiveReference,
                "types[A]".to_owned(),
                "Recursive shapes are unsupported; these named types refer to each other: `A`, `B`."
            ),
            (
                Code::RecursiveReference,
                "types[Self]".to_owned(),
                "Recursive shapes are unsupported; these named types refer to each other: `Self`."
            ),
        ]
    );
}

#[test]
fn record_keys_must_be_strings_ids_or_string_literals() {
    let types = [("Key", STRING.to_owned()), ("Count", FLOAT64.to_owned())];
    let valid = [
        STRING.to_owned(),
        id("_storage"),
        literal(r#""a""#),
        union(&[&literal(r#""a""#), &literal(r#""b""#), STRING]),
        reference("Key"),
    ];
    for key in valid {
        read_valid(&with_types(&record(&key, NULL), &types));
    }
    let invalid = [FLOAT64.to_owned(), literal("1"), union(&[STRING, NULL]), reference("Count")];
    for key in invalid {
        let json = with_types(&record(&key, NULL), &types);
        assert_only_failure(&json, Code::InvalidRecordKey, "functions[q:f].result.key");
    }
}

#[test]
fn table_documents_need_their_system_fields() {
    let system_id = || field("_id", &id("trips"));
    let created = || field("_creationTime", FLOAT64);
    let cases = [
        (STRING.to_owned(), "tables[trips].document"),
        (object(&[created()]), "tables[trips].document[_id]"),
        (object(&[optional_field("_id", &id("trips")), created()]), "tables[trips].document[_id]"),
        (object(&[field("_id", &id("_storage")), created()]), "tables[trips].document[_id]"),
        (
            object(&[system_id(), field("_creationTime", r#"{"kind": "int64"}"#)]),
            "tables[trips].document[_creationTime]",
        ),
        (
            union(&[&object(&[system_id(), created()]), &object(&[system_id()])]),
            "tables[trips].document.variants[1][_creationTime]",
        ),
    ];
    for (document_shape, path) in cases {
        let json = document(&[], &[table_with_document("trips", &document_shape)], &[]);
        assert_only_failure(&json, Code::InvalidValue, path);
    }
}

#[test]
fn table_documents_resolve_references_and_accept_dynamic() {
    let types = [
        (
            "tables/trips",
            object(&[field("_id", &reference("TripId")), field("_creationTime", DYNAMIC)]),
        ),
        ("TripId", id("trips")),
    ];
    let tables = [
        table_with_document("trips", &reference("tables/trips")),
        table_with_document("logs", DYNAMIC),
    ];
    let contract = read_valid(&document(&[], &tables, &types));
    assert_eq!(contract.tables.len(), 2);

    let wrong = [("tables/trips", object(&[field("_id", &id("trips"))]))];
    let json = document(&[], &[table_with_document("trips", &reference("tables/trips"))], &wrong);
    assert_eq!(
        failures(&json),
        [(Code::InvalidValue, "tables[trips].document[_creationTime]".to_owned())]
    );
}
