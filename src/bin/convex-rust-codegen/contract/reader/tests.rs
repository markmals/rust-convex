use super::read;
use super::test_support::{
    FLOAT64, NULL, STRING, assert_only_failure, document, failures, field, function,
    function_with_members, function_with_source, literal, object, only_failure, optional_field,
    read_valid, returning, table, table_with_document, union,
};
use crate::contract::diagnostic::Code;
use crate::contract::{FieldShape, Int64Semantic, Literal, ObjectShape, Shape, SourceLocation};

const UNKNOWN_KIND: &str = r#"{"kind": "map"}"#;

/// A raw function object; `members` replaces everything after `path`.
fn raw_function(members: &str) -> String {
    document(&[format!(r#"{{"path": "q:f", {members}}}"#)], &[], &[])
}

const VALID_MEMBERS: &str = r#""module": ["q"], "name": "f", "kind": "query", "arguments": {"kind": "object", "fields": []}, "result": {"kind": "null"}, "typeSource": "inferred""#;

fn result_shape(json: &str) -> Shape {
    read_valid(&returning(json)).functions.remove(0).result
}

#[test]
fn syntax_errors_carry_the_serde_json_location() {
    let diagnostics = read(br#"{"formatVersion": 1,"#).unwrap_err();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, Code::Syntax);
    assert_eq!(diagnostics[0].path, None);
    assert!(diagnostics[0].message.contains("line 1 column 20"), "{}", diagnostics[0].message);
}

#[test]
fn content_after_the_document_is_a_syntax_error() {
    let diagnostics = read(b"{} []").unwrap_err();
    assert_eq!(
        diagnostics.iter().map(|diagnostic| diagnostic.code).collect::<Vec<_>>(),
        [Code::Syntax]
    );
}

#[test]
fn the_root_must_be_an_object() {
    assert_only_failure("[]", Code::InvalidValue, "");
}

#[test]
fn an_unsupported_format_version_is_reported_alone() {
    let broken = document(&[function("q:f", &[], UNKNOWN_KIND)], &[], &[]);
    for version in ["2", "1.0", "1e0", "\"1\"", "-1", "null"] {
        let json =
            broken.replacen("\"formatVersion\": 1", &format!("\"formatVersion\": {version}"), 1);
        assert_only_failure(&json, Code::UnsupportedFormatVersion, "formatVersion");
    }
    let missing = broken.replacen("\"formatVersion\": 1,", "", 1);
    assert_only_failure(&missing, Code::UnsupportedFormatVersion, "");
}

#[test]
fn unexpected_members_are_reported_at_their_object() {
    let json = document(&[function_with_members("q:f", &[], NULL, r#", "extra": true"#)], &[], &[]);
    assert_only_failure(&json, Code::UnexpectedKey, "functions[q:f]");
    let shape = returning(r#"{"kind": "string", "extra": true}"#);
    assert_only_failure(&shape, Code::UnexpectedKey, "functions[q:f].result");
}

#[test]
fn root_problems_render_without_a_path() {
    let diagnostic = only_failure(&returning(NULL).replacen('{', r#"{"extra": true, "#, 1));
    assert_eq!((diagnostic.code, diagnostic.path.as_ref()), (Code::UnexpectedKey, None));
    assert_eq!(diagnostic.to_string(), "Unexpected member `extra`.");
}

#[test]
fn missing_members_are_reported_at_their_object() {
    let without_result = VALID_MEMBERS.replace(r#""result": {"kind": "null"}, "#, "");
    assert_only_failure(&raw_function(&without_result), Code::MissingKey, "functions[q:f]");
    assert_only_failure(&returning("{}"), Code::MissingKey, "functions[q:f].result");
}

#[test]
fn duplicate_members_are_reported_at_their_object() {
    let json = returning(NULL).replacen(
        r#""convexVersion": "1.50.0","#,
        r#""convexVersion": "1.50.0", "convexVersion": "1.50.0","#,
        1,
    );
    assert_only_failure(&json, Code::DuplicateKey, "provenance");
}

#[test]
fn invalid_values_are_reported_at_the_member() {
    let cases = [
        (returning(NULL).replacen(&"ab".repeat(32), "abc", 1), "provenance.sourceHash"),
        (returning(NULL).replacen(&"ab".repeat(32), &"g".repeat(64), 1), "provenance.sourceHash"),
        (returning(NULL).replacen(r#""test""#, r#""""#, 1), "provenance.exporterVersion"),
        (document(&[], &[], &[("", STRING.to_owned())]), "types[]"),
        (document(&[], &[table_with_document("", r#"{"kind": "dynamic"}"#)], &[]), "tables[].name"),
        (raw_function(&VALID_MEMBERS.replace(r#"["q"]"#, r#"["q", ""]"#)), "functions[q:f].module[1]"),
        (raw_function(&VALID_MEMBERS.replace(r#""query""#, r#""subscription""#)), "functions[q:f].kind"),
        (raw_function(&VALID_MEMBERS.replace(r#""inferred""#, r#""guessed""#)), "functions[q:f].typeSource"),
        (document(&[r#"{"path": 5, "module": [], "name": "f", "kind": "query", "arguments": {"kind": "object", "fields": []}, "result": {"kind": "null"}, "typeSource": "inferred"}"#.to_owned()], &[], &[]), "functions[0].path"),
        (raw_function(&VALID_MEMBERS.replace(r#"{"kind": "object", "fields": []}"#, STRING)), "functions[q:f].arguments"),
        (returning(r#""string""#), "functions[q:f].result"),
        (returning(r#"{"kind": 1}"#), "functions[q:f].result"),
        (returning(r#"{"kind": "id", "table": ""}"#), "functions[q:f].result.table"),
        (returning(r#"{"kind": "int64", "semantic": "wallClock"}"#), "functions[q:f].result.semantic"),
        (returning(r#"{"kind": "union", "variants": {}}"#), "functions[q:f].result.variants"),
        (returning(r#"{"kind": "object", "fields": [{"name": "x", "type": {"kind": "null"}, "optional": 0}]}"#), "functions[q:f].result[x]"),
        (returning(r#"{"kind": "object", "fields": [{"name": 1, "type": {"kind": "null"}, "optional": false}]}"#), "functions[q:f].result.fields[0]"),
        (returning(NULL).replacen(r#""types": {}"#, r#""types": []"#, 1), "types"),
        (returning(NULL).replacen(r#""tables": []"#, r#""tables": {}"#, 1), "tables"),
    ];
    for (json, path) in cases {
        assert_only_failure(&json, Code::InvalidValue, path);
    }
}

#[test]
fn function_sources_must_be_repository_relative_with_one_based_lines() {
    let cases = [
        (r#"{"file": "/abs/q.ts", "line": 1}"#, "functions[q:f].source.file"),
        (r#"{"file": "convex\\q.ts", "line": 1}"#, "functions[q:f].source.file"),
        (r#"{"file": "", "line": 1}"#, "functions[q:f].source.file"),
        (r#"{"file": "q.ts", "line": 0}"#, "functions[q:f].source.line"),
        (r#"{"file": "q.ts", "line": 1.5}"#, "functions[q:f].source.line"),
        (r#"{"file": "q.ts", "line": "1"}"#, "functions[q:f].source.line"),
    ];
    for (source, path) in cases {
        let json = raw_function(&format!(r#"{VALID_MEMBERS}, "source": {source}"#));
        let diagnostic = only_failure(&json);
        assert_eq!(
            (diagnostic.code, diagnostic.path.map(|path| path.to_string())),
            (Code::InvalidValue, Some(path.to_owned()))
        );
        assert_eq!(diagnostic.source, None, "an invalid source is not attributed to itself");
    }
}

#[test]
fn unknown_shape_kinds_are_reported_at_the_shape() {
    assert_only_failure(&returning(UNKNOWN_KIND), Code::UnknownShapeKind, "functions[q:f].result");
}

#[test]
fn shape_errors_inside_a_function_carry_its_source() {
    let json = document(
        &[function_with_source("events:list", &[field("x", UNKNOWN_KIND)], NULL)],
        &[],
        &[],
    );
    let diagnostic = only_failure(&json);
    let source = SourceLocation { file: "convex/events.ts".to_owned(), line: 7 };
    assert_eq!(diagnostic.source, Some(source));
    assert_eq!(
        diagnostic.to_string(),
        "functions[events:list].arguments[x]: Unknown shape kind `map`. (defined at convex/events.ts:7)"
    );
}

#[test]
fn named_types_must_be_unique() {
    let json = document(&[], &[], &[("A", STRING.to_owned()), ("A", FLOAT64.to_owned())]);
    assert_only_failure(&json, Code::DuplicateType, "types[A]");
}

#[test]
fn object_fields_must_be_unique() {
    let json = document(
        &[function("q:f", &[field("x", STRING), optional_field("x", NULL)], NULL)],
        &[],
        &[],
    );
    assert_only_failure(&json, Code::DuplicateField, "functions[q:f].arguments[x]");
}

#[test]
fn literals_must_be_strings_booleans_numbers_or_canonical_int64_envelopes() {
    let invalid = [
        "null",
        "[]",
        r#"{"$integer": "AQAAAAAAAA=="}"#,
        r#"{"$integer": "AQAAAAAAAAAA"}"#,
        r#"{"$integer": "AQAAAAAAAAB="}"#,
        r#"{"$integer": "AQAAAAAAAAA"}"#,
        r#"{"$integer": 1}"#,
        r#"{"$integer": "AQAAAAAAAAA=", "$float": "AQAAAAAAAAA="}"#,
        r#"{"$int": "AQAAAAAAAAA="}"#,
    ];
    for value in invalid {
        assert_only_failure(
            &returning(&literal(value)),
            Code::InvalidLiteral,
            "functions[q:f].result",
        );
    }
}

#[test]
fn int64_literals_decode_little_endian_twos_complement() {
    let cases = [
        ("AQAAAAAAAAA=", 1),
        ("//////////8=", -1),
        ("/////////38=", i64::MAX),
        ("AAAAAAAAAIA=", i64::MIN),
    ];
    for (encoded, expected) in cases {
        let shape = result_shape(&literal(&format!(r#"{{"$integer": "{encoded}"}}"#)));
        assert_eq!(shape, Shape::Literal(Literal::Int64(expected)), "{encoded}");
    }
}

#[test]
fn other_literals_keep_their_json_value() {
    assert_eq!(result_shape(&literal(r#""ok""#)), Shape::Literal(Literal::String("ok".to_owned())));
    assert_eq!(result_shape(&literal("true")), Shape::Literal(Literal::Boolean(true)));
    for (lexeme, expected) in
        [("3", 3.0), ("-2", -2.0), ("1.5e3", 1500.0), ("-0", 0.0), ("0.1", 0.1)]
    {
        assert_eq!(
            result_shape(&literal(lexeme)),
            Shape::Literal(Literal::Float64(expected)),
            "{lexeme}"
        );
    }
}

#[test]
fn unions_need_a_variant() {
    assert_only_failure(&returning(&union(&[])), Code::EmptyUnion, "functions[q:f].result");
}

#[test]
fn shapes_read_into_the_model() {
    let json = r#"{"kind": "tuple", "elements": [
        {"kind": "boolean"}, {"kind": "bytes"}, {"kind": "int64", "semantic": "commitTimestamp"},
        {"kind": "array", "element": {"kind": "dynamic"}},
        {"kind": "record", "key": {"kind": "string"}, "value": {"kind": "int64"}}
    ]}"#;
    let expected = Shape::Tuple {
        elements: vec![
            Shape::Boolean,
            Shape::Bytes,
            Shape::Int64 { semantic: Some(Int64Semantic::CommitTimestamp) },
            Shape::Array { element: Box::new(Shape::Dynamic) },
            Shape::Record {
                key: Box::new(Shape::String),
                value: Box::new(Shape::Int64 { semantic: None }),
            },
        ],
    };
    assert_eq!(result_shape(json), expected);
}

#[test]
fn object_fields_are_sorted_by_wire_name() {
    let fields =
        [field("b", STRING), optional_field("a", NULL), field("B", FLOAT64), field("_x", STRING)];
    let Shape::Object(ObjectShape { fields }) = result_shape(&object(&fields)) else {
        panic!("expected an object shape");
    };
    let names: Vec<&str> = fields.iter().map(|field| field.name.as_str()).collect();
    assert_eq!(names, ["B", "_x", "a", "b"]);
    assert_eq!(fields[2], FieldShape { name: "a".to_owned(), shape: Shape::Null, optional: true });
}

#[test]
fn every_problem_is_collected_and_sorted() {
    let json = document(
        &[function("b:f", &[], UNKNOWN_KIND), function("a:f", &[field("x", &union(&[]))], NULL)],
        &[],
        &[],
    )
    .replacen(&"ab".repeat(32), "short", 1);
    assert_eq!(
        failures(&json),
        [
            (Code::EmptyUnion, "functions[a:f].arguments[x]".to_owned()),
            (Code::UnknownShapeKind, "functions[b:f].result".to_owned()),
            (Code::InvalidValue, "provenance.sourceHash".to_owned()),
        ]
    );
}

#[test]
fn valid_contracts_sort_functions_and_tables() {
    let functions = [
        function("b:x", &[], NULL),
        function("admin/users:list", &[], NULL),
        function("a", &[], NULL),
    ];
    let contract = read_valid(&document(
        &functions,
        &[table("zebras"), table("apes")],
        &[("T", STRING.to_owned())],
    ));
    let paths: Vec<&str> =
        contract.functions.iter().map(|function| function.path.as_str()).collect();
    assert_eq!(paths, ["a", "admin/users:list", "b:x"]);
    let tables: Vec<&str> = contract.tables.iter().map(|table| table.name.as_str()).collect();
    assert_eq!(tables, ["apes", "zebras"]);
    assert_eq!(contract.functions[1].module, ["admin", "users"]);
    assert_eq!(contract.types.get("T"), Some(&Shape::String));
    assert_eq!(contract.provenance.source_hash, "ab".repeat(32));
}

#[test]
fn reads_the_exporter_fixture() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/exporter-backend.json");
    let contract = read_valid(&std::fs::read_to_string(fixture).unwrap());
    assert_eq!(contract.functions.len(), 22);
    assert!(contract.functions.windows(2).all(|pair| pair[0].path < pair[1].path));
    let tables: Vec<&str> = contract.tables.iter().map(|table| table.name.as_str()).collect();
    assert_eq!(tables, ["channels", "messages"]);
    assert_eq!(contract.provenance.convex_version, "1.50.0");
    let summary = &contract.functions[0];
    assert_eq!(summary.path, "actions:channelSummary");
    assert_eq!(
        summary.source,
        Some(SourceLocation { file: "fixtures/backend/convex/actions.ts".to_owned(), line: 14 })
    );
    let Some(Shape::Object(message)) = contract.types.get("tables/messages") else {
        panic!("expected `tables/messages` to be an object shape");
    };
    let committed_at = message.fields.iter().find(|field| field.name == "committedAt").unwrap();
    assert_eq!(committed_at.shape, Shape::Int64 { semantic: Some(Int64Semantic::CommitTimestamp) });
}
