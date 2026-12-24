//! Reading the contract: format violations are `<file>: error: <contract path>: <message>`
//! diagnostics, every one is reported, and nothing is written.

use std::ffi::OsStr;

use crate::support::shapes::{
    Contract, SOURCE_HASH, array, bytes, dynamic, float64, function_at, id, int64, literal, null,
    object, query, record, reference, required, sample, string, table, table_with_document, text,
    union,
};
use crate::support::{codegen, generate};

#[test]
fn an_unsupported_format_version_is_reported_alone() {
    let broken = sample()
        .function(query("trips:search", [required("ownerId", id("owners"))], reference("Missing")))
        .json();

    for version in ["2", "0", "\"1\""] {
        let json =
            broken.replacen("\"formatVersion\":1", &format!("\"formatVersion\":{version}"), 1);
        let generated = generate(&json);
        let lines = generated.diagnostics();
        assert_eq!(lines.len(), 1, "formatVersion {version} was not reported alone: {lines:#?}");
        assert!(lines[0].contains("formatVersion"), "{lines:#?}");
    }
}

#[test]
fn a_missing_format_version_is_reported_alone() {
    let json = sample().function(query("trips:search", [], reference("Missing"))).json().replacen(
        "\"formatVersion\":1,",
        "",
        1,
    );

    let generated = generate(&json);

    let lines = generated.diagnostics();
    assert_eq!(lines.len(), 1, "{lines:#?}");
    assert!(lines[0].contains("formatVersion"), "{lines:#?}");
}

#[test]
fn malformed_json_is_reported() {
    let json = sample().json();
    let truncated = &json[..json.len() / 2];

    generate(truncated).diagnostics();
    generate("").diagnostics();
}

#[test]
fn a_dangling_reference_is_reported() {
    let contract = sample().function(query("trips:search", [], reference("Missing")));

    let generated = generate(&contract.json());

    let line = generated.reported("functions[trips:search].result");
    assert!(line.contains("Missing"), "{line}");
}

#[test]
fn an_id_of_an_unknown_table_is_reported() {
    let contract =
        sample().function(query("trips:search", [required("ownerId", id("owners"))], string()));

    let generated = generate(&contract.json());

    let line = generated.reported("functions[trips:search].arguments[ownerId]");
    assert!(line.contains("owners"), "{line}");
}

#[test]
fn storage_ids_need_no_table() {
    let contract =
        sample().function(query("trips:search", [required("photo", id("_storage"))], string()));

    generate(&contract.json()).module();
}

#[test]
fn recursive_named_types_are_reported_once_per_cycle() {
    let contract = sample()
        .named("A", object([required("next", reference("B"))]))
        .named("B", array(reference("A")))
        .named("C", object([required("children", array(reference("C")))]));

    let generated = generate(&contract.json());

    let lines = generated.diagnostics();
    assert_eq!(lines.len(), 2, "expected one diagnostic per cycle: {lines:#?}");
    let types_prefix = format!("{}: error: types[", generated.contract.display());
    assert!(lines.iter().all(|line| line.starts_with(&types_prefix)), "{lines:#?}");
    assert!(lines.iter().any(|line| line.contains("types[C]")), "{lines:#?}");
}

#[test]
fn a_duplicate_function_path_is_reported() {
    let contract = sample().function(query("trips:search", [], string())).function(query(
        "trips:search",
        [],
        float64(),
    ));

    generate(&contract.json()).reported("functions[trips:search]");
}

#[test]
fn a_duplicate_table_name_is_reported() {
    let contract = sample().table(table("trips", []));

    generate(&contract.json()).reported("tables[trips]");
}

#[test]
fn a_duplicate_field_name_is_reported() {
    let contract = sample().function(query(
        "trips:search",
        [required("text", string()), required("text", float64())],
        string(),
    ));

    generate(&contract.json()).reported("functions[trips:search].arguments");
}

#[test]
fn an_invalid_record_key_is_reported() {
    let contract = sample().function(query(
        "trips:search",
        [required("scores", record(float64(), string()))],
        string(),
    ));

    generate(&contract.json()).reported("functions[trips:search].arguments[scores]");
}

#[test]
fn table_documents_need_their_system_fields() {
    let without_id = object([required("_creationTime", float64()), required("name", string())]);
    let integer_creation_time =
        object([required("_creationTime", int64()), required("_id", id("users"))]);
    let foreign_id = object([required("_creationTime", float64()), required("_id", id("trips"))]);
    let contract = Contract::new()
        .table(table_with_document("trips", without_id))
        .table(table_with_document("users", integer_creation_time))
        .table(table_with_document("visits", foreign_id));

    let generated = generate(&contract.json());

    generated.reported("tables[trips].document");
    generated.reported("tables[users].document");
    generated.reported("tables[visits].document");
}

#[test]
fn a_dynamic_document_is_accepted() {
    let contract = Contract::new().table(table_with_document("logs", dynamic()));

    generate(&contract.json()).module();
}

#[test]
fn a_function_problem_names_its_backend_source() {
    let contract =
        sample().function(function_at("query", "trips:search", [], reference("Missing"), 42));

    let generated = generate(&contract.json());

    let line = generated.reported("functions[trips:search].result");
    assert!(line.ends_with("(defined at convex/trips.ts:42)"), "{line}");
}

#[test]
fn every_reading_problem_is_reported() {
    let contract = sample()
        .function(query("trips:search", [required("ownerId", id("owners"))], string()))
        .function(query("trips:show", [], reference("Missing")));

    let generated = generate(&contract.json());

    generated.reported("functions[trips:search].arguments[ownerId]");
    generated.reported("functions[trips:show].result");
}

#[test]
fn diagnostics_are_reported_in_a_stable_order() {
    let contract = sample()
        .function(query("trips:search", [required("ownerId", id("owners"))], reference("Gone")))
        .function(query(
            "trips:show",
            [required("b", id("b")), required("c", id("c"))],
            reference("Missing"),
        ))
        .table(table("trips", []))
        .json();

    let generated = generate(&contract);
    assert!(generated.diagnostics().len() >= 5, "{:#?}", generated.outcome);
    let arguments: [&dyn AsRef<OsStr>; 4] =
        [&"--contract", &generated.contract, &"--output", &generated.output];
    for _ in 0..3 {
        let again = codegen(generated.scratch.path(), &arguments);
        assert_eq!(again.stderr, generated.outcome.stderr);
    }
}

#[test]
fn an_unexpected_member_is_reported() {
    let function = query("trips:search", [], string()).replacen(
        "\"typeSource\":\"inferred\"",
        "\"typeSource\":\"inferred\",\"visibility\":\"public\"",
        1,
    );
    let contract = sample().function(function);

    let generated = generate(&contract.json());

    let line = generated.reported("functions[trips:search]");
    assert!(line.contains("visibility"), "{line}");
}

#[test]
fn a_source_hash_must_be_a_sha256_digest() {
    let json = sample().json().replacen(SOURCE_HASH, "not-a-digest", 1);

    let generated = generate(&json);

    let lines = generated.diagnostics();
    assert!(lines.iter().any(|line| line.contains("sourceHash")), "{lines:#?}");
}

#[test]
fn a_source_file_must_be_repository_relative() {
    let function = query("trips:search", [], string()).replacen(
        "\"file\":\"convex/trips.ts\"",
        "\"file\":\"/Users/someone/convex/trips.ts\"",
        1,
    );

    generate(&sample().function(function).json()).reported("functions[trips:search]");
}

#[test]
fn values_outside_their_enumerations_are_reported() {
    let cases = [
        ("\"kind\":\"query\"", "\"kind\":\"subscription\""),
        ("\"typeSource\":\"inferred\"", "\"typeSource\":\"guessed\""),
        ("\"line\":1", "\"line\":0"),
        ("\"name\":\"search\"", "\"name\":\"\""),
    ];
    for (from, to) in cases {
        let function = query("trips:search", [], string()).replacen(from, to, 1);
        println!("function: {function}");
        generate(&sample().function(function).json()).reported("functions[trips:search]");
    }
}

#[test]
fn members_must_match_the_format() {
    let field = required("text", string());
    let cases = [
        ("\"optional\":false,", "", "a missing member"),
        ("\"optional\":false", "\"optional\":\"no\"", "a member of the wrong JSON type"),
        (
            "{\"kind\":\"string\"}",
            "{\"kind\":\"string\",\"kind\":\"string\"}",
            "a duplicate member",
        ),
        ("{\"kind\":\"string\"}", "{\"kind\":\"text\"}", "an unknown shape kind"),
        (
            "{\"kind\":\"string\"}",
            "{\"kind\":\"int64\",\"semantic\":\"wallClock\"}",
            "an unknown semantic",
        ),
        (
            "{\"kind\":\"string\"}",
            "{\"kind\":\"string\",\"semantic\":\"commitTimestamp\"}",
            "a semantic on a string",
        ),
        ("\"module\":[\"trips\"]", "\"module\":[\"\"]", "an empty module segment"),
    ];
    for (from, to, problem) in cases {
        let function = query("trips:search", [field.clone()], string()).replacen(from, to, 1);
        println!("{problem}: {function}");
        generate(&sample().function(function).json()).reported("functions[trips:search]");
    }
}

#[test]
fn literals_must_be_strings_booleans_finite_numbers_or_integer_envelopes() {
    for value in ["null", "[1]", "{\"$float\":\"AAAAAAAA+H8=\"}"] {
        let contract =
            sample().function(query("trips:search", [required("value", literal(value))], string()));
        println!("literal {value}");
        generate(&contract.json()).reported("functions[trips:search].arguments[value]");
    }
}

#[test]
fn a_literal_number_beyond_float64_is_rejected() {
    let contract =
        sample().function(query("trips:search", [required("value", literal("1e400"))], string()));

    generate(&contract.json()).diagnostics();
}

#[test]
fn record_keys_must_be_strings_ids_or_string_literals() {
    for key in [literal("true"), literal("1"), bytes(), union([text("a"), float64()])] {
        let contract = sample().function(query(
            "trips:search",
            [required("value", record(key, string()))],
            string(),
        ));
        generate(&contract.json()).reported("functions[trips:search].arguments[value]");
    }
}

#[test]
fn a_function_without_a_source_is_accepted() {
    let function = query("trips:search", [], string()).replacen(
        ",\"source\":{\"file\":\"convex/trips.ts\",\"line\":1}",
        "",
        1,
    );

    generate(&sample().function(function).json()).module();
}

#[test]
fn provenance_values_must_be_nonempty() {
    let json = sample().json().replacen(
        "\"typescriptVersion\":\"5.9.3\"",
        "\"typescriptVersion\":\"\"",
        1,
    );

    let generated = generate(&json);

    let lines = generated.diagnostics();
    assert!(lines.iter().any(|line| line.contains("typescriptVersion")), "{lines:#?}");
}

#[test]
fn an_empty_union_is_reported() {
    let contract =
        sample().function(query("trips:search", [required("value", union([]))], string()));

    generate(&contract.json()).reported("functions[trips:search].arguments[value]");
}

#[test]
fn a_non_canonical_integer_literal_is_reported() {
    let short = literal(r#"{"$integer":"AQ=="}"#);
    let contract = sample().function(query("trips:search", [required("value", short)], string()));

    generate(&contract.json()).reported("functions[trips:search].arguments[value]");
}

#[test]
fn field_names_convex_rejects_are_reported() {
    for name in ["$bad", "café", "line\nbreak", &"k".repeat(1025)] {
        let contract = sample().function(query("trips:search", [required(name, string())], null()));

        let generated = generate(&contract.json());

        let line = generated.reported("functions[trips:search].arguments[");
        assert!(line.contains("not one Convex accepts"), "{line}");
    }
}

#[test]
fn record_key_literals_convex_rejects_are_reported() {
    let keys = union([text("fine"), text("$reserved")]);
    let contract = sample().function(query(
        "trips:search",
        [required("flags", record(keys, string()))],
        null(),
    ));

    let generated = generate(&contract.json());

    generated.reported("functions[trips:search].arguments[flags].key");
}

#[test]
fn a_path_must_match_the_module_and_name() {
    let mismatched = sample().function(query("trips:search", [], null())).json().replacen(
        "\"path\":\"trips:search\"",
        "\"path\":\"trips:find\"",
        1,
    );
    let generated = generate(&mismatched);
    let line = generated.reported("functions[trips:find].path");
    assert!(line.contains("expected `trips:search`"), "{line}");

    let rootless = sample().function(query("trips:search", [], null())).json().replacen(
        "\"module\":[\"trips\"],\"name\":\"search\"",
        "\"module\":[],\"name\":\"search\"",
        1,
    );
    generate(&rootless).reported("functions[trips:search].module");
}

#[test]
fn backend_text_never_escapes_comments_in_the_generated_module() {
    let fence =
        "\n```\nstd::fs::write(\"/tmp/injected\", \"ran\").unwrap();\n```\n    indented();\n";
    let json = sample()
        .function(query("trips:search", [required("x`[Foo]`", string())], null()))
        .json()
        .replacen("\"convex/trips.ts\"", &format!("{:?}", format!("convex/trips.ts{fence}")), 1)
        .replacen(
            "\"exporterVersion\":\"",
            "\"exporterVersion\":\"x\\npub fn injected() {}\\n//",
            1,
        )
        .replacen("\"convexVersion\":\"", "\"convexVersion\":\"\\r\u{202E}", 1);

    let module = generate(&json).module();

    let code = module.lines().filter(|line| !line.trim_start().starts_with("//"));
    assert!(code.clone().all(|line| !line.contains("injected")), "{module}");
    assert!(!module.contains("```"), "backend text opened a code fence: {module}");
    let comments = module.lines().filter(|line| line.trim_start().starts_with("//"));
    assert!(
        comments.clone().all(|line| !line.contains("[Foo]`")),
        "a name closed a code span: {module}"
    );
    assert!(!module.contains('\r') && !module.contains('\u{202E}'), "{module}");
    let comment_lines = module.lines().filter(|line| line.contains("injected"));
    assert!(comment_lines.clone().all(|line| line.trim_start().starts_with("//")), "{module}");
}
