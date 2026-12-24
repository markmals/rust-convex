//! Shapes format version 1 allows but Rust generation refuses, and names that need overrides.

use crate::support::shapes::{
    Contract, array, boolean, dynamic, float64, function_at, id, literal, null, object, optional,
    query, record, reference, required, string, table, text, tuple, union,
};
use crate::support::{Scratch, configuration_naming, generate, generate_configured, read};

const VALUE: &str = "functions[events:list].arguments[value]";

/// `events:list` with one required argument `value` of `shape`, beside `trips` and `users`.
fn with_argument(shape: String) -> Contract {
    with_arguments([required("value", shape)])
}

fn with_arguments(arguments: impl IntoIterator<Item = String>) -> Contract {
    Contract::new()
        .function(query("events:list", arguments, null()))
        .table(table("trips", []))
        .table(table("users", []))
}

fn assert_generates(contract: &Contract) {
    let json = contract.json();
    println!("contract: {json}");
    generate(&json).module();
}

fn assert_rejected_at(contract: &Contract, contract_path: &str) {
    let json = contract.json();
    println!("contract: {json}");
    generate(&json).reported(contract_path);
}

fn assert_rejected_mentioning(contract: &Contract, text: &str) {
    let json = contract.json();
    println!("contract: {json}");
    let generated = generate(&json);
    let lines = generated.diagnostics();
    assert!(
        lines.iter().any(|line| line.contains(text)),
        "no diagnostic mentions `{text}`: {lines:#?}"
    );
}

/// Generates with a `[names]` table holding the single entry `names`, and returns the module.
fn generate_with_names(contract: &Contract, names: &str) -> String {
    let scratch = Scratch::new();
    let configuration = configuration_naming(&[names]);
    let (_, outcome) = generate_configured(&scratch, &contract.json(), &configuration);
    outcome.assert_code(0);
    read(&scratch.join("convex_api.rs"))
}

fn kinded(kind: &str, fields: impl IntoIterator<Item = String>) -> String {
    object(std::iter::once(required("kind", text(kind))).chain(fields))
}

#[test]
fn distinguishable_unions_generate() {
    let cases = [
        union([string(), float64()]),
        union([text("a"), text("b"), float64()]),
        union([id("trips"), float64(), boolean()]),
        union([string(), null()]),
        union([dynamic(), null()]),
        union([array(string()), object([required("x", string())])]),
        union([kinded("a", [required("x", string())]), kinded("b", [required("y", float64())])]),
        union([
            object([required("kind", union([text("a"), text("b")]))]),
            object([required("kind", text("c")), required("y", float64())]),
        ]),
        union([union([string(), null()]), float64()]),
        union([union([text("a"), text("b")]), text("c")]),
        union([string(), string()]),
        union([id("trips"), id("trips"), null()]),
        union([union([string(), float64()]), string()]),
    ];
    for shape in cases {
        assert_generates(&with_argument(shape));
    }
}

#[test]
fn string_variants_that_are_not_distinct_literals_overlap() {
    let cases = [
        union([string(), id("trips")]),
        union([id("trips"), id("users")]),
        union([text("a"), string()]),
        union([literal("1.5"), float64()]),
    ];
    for shape in cases {
        assert_rejected_at(&with_argument(shape), VALUE);
    }
}

#[test]
fn object_variants_without_a_distinct_required_literal_field_overlap() {
    let cases = [
        union([object([required("a", string())]), object([required("b", float64())])]),
        union([
            kinded("same", [required("x", string())]),
            kinded("same", [required("y", string())]),
        ]),
        union([
            object([optional("kind", text("a")), required("x", string())]),
            object([optional("kind", text("b")), required("y", string())]),
        ]),
        union([
            object([required("kind", union([text("a"), text("b")]))]),
            object([required("kind", text("b")), required("y", float64())]),
        ]),
        union([record(string(), float64()), object([required("x", string())])]),
    ];
    for shape in cases {
        assert_rejected_at(&with_argument(shape), VALUE);
    }
}

#[test]
fn several_array_variants_overlap() {
    let cases = [
        union([array(string()), array(float64())]),
        union([tuple([string()]), array(float64())]),
        union([tuple([string()]), tuple([string(), string()])]),
    ];
    for shape in cases {
        assert_rejected_at(&with_argument(shape), VALUE);
    }
}

#[test]
fn dynamic_beside_another_variant_overlaps() {
    for shape in [union([dynamic(), string()]), union([dynamic(), float64(), null()])] {
        assert_rejected_at(&with_argument(shape), VALUE);
    }
}

#[test]
fn a_nullable_named_type_beside_another_variant_overlaps() {
    let contract = with_argument(union([reference("Maybe"), float64()]))
        .named("Maybe", union([string(), null()]));

    assert_rejected_at(&contract, VALUE);
}

#[test]
fn overlapping_unions_name_their_backend_source() {
    let shape = union([string(), id("trips")]);
    let contract = Contract::new()
        .function(function_at("query", "events:list", [required("value", shape)], null(), 7))
        .table(table("trips", []));

    let generated = generate(&contract.json());

    let line = generated.reported(VALUE);
    assert!(line.ends_with("(defined at convex/events.ts:7)"), "{line}");
}

#[test]
fn a_diagnostic_without_a_recorded_source_has_no_attribution() {
    let function = query("events:list", [required("value", tuple([]))], null()).replacen(
        ",\"source\":{\"file\":\"convex/events.ts\",\"line\":1}",
        "",
        1,
    );
    let contract = Contract::new().function(function);

    let generated = generate(&contract.json());

    let line = generated.reported(VALUE);
    assert!(!line.contains("(defined at"), "{line}");
}

#[test]
fn record_keys_mixing_ids_with_other_keys_are_rejected() {
    let cases = [
        record(union([id("trips"), id("users")]), string()),
        record(union([id("trips"), text("a")]), string()),
    ];
    for shape in cases {
        assert_rejected_at(&with_argument(shape), VALUE);
    }
}

#[test]
fn supported_record_keys_generate() {
    let cases = [
        record(string(), float64()),
        record(id("trips"), float64()),
        record(text("a"), float64()),
        record(union([text("a"), text("b")]), float64()),
    ];
    for shape in cases {
        assert_generates(&with_argument(shape));
    }
}

#[test]
fn tuples_need_between_one_and_twelve_elements() {
    assert_rejected_at(&with_argument(tuple([])), VALUE);
    assert_rejected_at(&with_argument(tuple((0..13).map(|_| float64()))), VALUE);
    assert_generates(&with_argument(tuple([float64()])));
    assert_generates(&with_argument(tuple((0..12).map(|_| float64()))));
}

#[test]
fn fields_whose_rust_names_collide_are_reported_with_both_paths() {
    let contract = with_arguments([required("userId", string()), required("user_id", string())]);

    let generated = generate(&contract.json());

    let line = generated.reported("functions[events:list].arguments[user");
    assert!(line.contains("functions[events:list].arguments[userId]"), "{line}");
    assert!(line.contains("functions[events:list].arguments[user_id]"), "{line}");

    let module = generate_with_names(
        &contract,
        "\"functions[events:list].arguments[user_id]\" = \"user_id_snake\"",
    );
    assert!(module.contains("pub user_id: String"), "{module}");
    assert!(module.contains("pub user_id_snake: String"), "{module}");
}

#[test]
fn functions_whose_rust_names_collide_are_reported_with_both_paths() {
    let contract = Contract::new().function(query("events:getUser", [], string())).function(query(
        "events:get_user",
        [],
        string(),
    ));

    let generated = generate(&contract.json());

    let line = generated.reported("functions[events:get");
    assert!(line.contains("functions[events:getUser]"), "{line}");
    assert!(line.contains("functions[events:get_user]"), "{line}");
}

#[test]
fn other_declarations_whose_rust_names_collide_are_reported_with_both_paths() {
    let named_types = Contract::new()
        .named("tables/events", object([required("x", string())]))
        .named("tablesEvents", object([required("y", string())]));
    assert_collision(&named_types, "types[tables/events]", "types[tablesEvents]");

    let tables = Contract::new().table(table("tripLogs", [])).table(table("trip_logs", []));
    assert_collision(&tables, "tables[tripLogs]", "tables[trip_logs]");

    let modules = Contract::new().function(query("adminTools:list", [], string())).function(query(
        "admin_tools:show",
        [],
        string(),
    ));
    assert_collision(&modules, "modules[adminTools]", "modules[admin_tools]");
}

#[test]
fn an_override_can_cause_a_collision() {
    let scratch = Scratch::new();
    let contract = Contract::new().function(query("events:list", [], string())).function(query(
        "events:show",
        [],
        string(),
    ));
    let configuration = configuration_naming(&["\"functions[events:list]\" = \"Show\""]);

    let (config, outcome) = generate_configured(&scratch, &contract.json(), &configuration);

    assert_eq!(outcome.code, Some(1), "{outcome:#?} (configuration {})", config.display());
    let both = |line: &&str| {
        line.contains("functions[events:list]") && line.contains("functions[events:show]")
    };
    assert!(outcome.stderr.lines().any(|line| both(&line)), "{outcome:#?}");
    assert!(!scratch.join("convex_api.rs").exists());
}

#[test]
fn a_type_module_that_cannot_be_named_suggests_an_override() {
    let contract =
        Contract::new().function(query("m:Super", [required("value", string())], null()));

    let generated = generate(&contract.json());
    let line = generated.reported("functions[m:Super]");
    assert!(line.contains("add a `names` override for `functions[m:Super]`"), "{line}");

    let module = generate_with_names(&contract, "\"functions[m:Super]\" = \"SuperQuery\"");
    assert!(module.contains("pub struct SuperQuery {"), "{module}");
}

#[test]
fn a_keyword_variant_override_is_a_raw_identifier() {
    let contract = Contract::new().function(query(
        "m:f",
        [required("e", union([object([required("x", string())]), string()]))],
        null(),
    ));

    let module =
        generate_with_names(&contract, "\"functions[m:f].arguments[e].variants[0]\" = \"match\"");

    assert!(module.contains("r#match(e::Match),"), "{module}");
    assert!(module.contains("Self::r#match(value) =>"), "{module}");
}

fn assert_collision(contract: &Contract, first: &str, second: &str) {
    let json = contract.json();
    println!("contract: {json}");
    let generated = generate(&json);
    let lines = generated.diagnostics();
    let both = |line: &&str| line.contains(first) && line.contains(second);
    assert!(lines.iter().any(both), "no diagnostic names {first} and {second}: {lines:#?}");
}

#[test]
fn a_module_path_colliding_with_a_function_module_is_reported() {
    let contract = Contract::new()
        .function(query("events/list:get", [], string()))
        .function(query("events:list", [], string()));

    let generated = generate(&contract.json());

    let lines = generated.diagnostics();
    let both = |line: &&str| {
        line.contains("modules[events/list]") && line.contains("functions[events:list]")
    };
    assert!(lines.iter().any(both), "no diagnostic names both declarations: {lines:#?}");
}

#[test]
fn reserved_names_are_reported() {
    let output_argument = with_arguments([required("output", object([required("x", string())]))]);
    assert_rejected_at(&output_argument, "functions[events:list].arguments[output]");

    let result_argument = with_arguments([required("result", object([required("x", string())]))]);
    assert_rejected_at(&result_argument, "functions[events:list].arguments[result]");

    let option_function = Contract::new().function(query("events:option", [], string()));
    assert_rejected_at(&option_function, "functions[events:option]");

    let string_type = Contract::new().named("String", object([required("x", string())]));
    assert_rejected_at(&string_type, "types[String]");
}

#[test]
fn root_module_names_are_reserved_when_the_root_module_is_generated() {
    let tables_module =
        Contract::new().function(query("tables:list", [], string())).table(table("trips", []));
    assert_rejected_mentioning(&tables_module, "modules[tables]");

    let types_module =
        Contract::new().function(query("types:list", [], string())).named("Status", text("ok"));
    assert_rejected_mentioning(&types_module, "modules[types]");
}

#[test]
fn root_module_names_are_reserved_without_tables_or_named_types() {
    let tables_module = Contract::new().function(query("tables:list", [], string()));
    assert_rejected_mentioning(&tables_module, "modules[tables]");

    let types_module = Contract::new().function(query("types:list", [], string()));
    assert_rejected_mentioning(&types_module, "modules[types]");
}

#[test]
fn a_reserved_name_is_resolved_with_an_override() {
    let contract = Contract::new().function(query("events:option", [], string()));

    let module = generate_with_names(&contract, "\"functions[events:option]\" = \"OptionRequest\"");

    assert!(module.contains("pub struct OptionRequest;"), "{module}");
    assert!(module.contains("const PATH: &'static str = \"events:option\";"), "{module}");
}

#[test]
fn a_field_that_cannot_be_a_raw_identifier_needs_an_override() {
    for name in ["self", "super", "crate", "Self"] {
        let contract = with_arguments([required(name, string())]);
        assert_rejected_at(&contract, &format!("functions[events:list].arguments[{name}]"));
    }

    let contract = with_arguments([required("self", string())]);
    let module =
        generate_with_names(&contract, "\"functions[events:list].arguments[self]\" = \"itself\"");
    assert!(module.contains("pub itself: String"), "{module}");
    assert!(module.contains("object.required(\"self\", &self.itself)"), "{module}");
}

#[test]
fn a_field_without_ascii_letters_or_digits_needs_an_override() {
    let contract = with_arguments([required("--", string())]);

    assert_rejected_at(&contract, "functions[events:list].arguments[--]");

    let module =
        generate_with_names(&contract, "\"functions[events:list].arguments[--]\" = \"dashes\"");
    assert!(module.contains("pub dashes: String"), "{module}");
    assert!(module.contains("object.required(\"--\", &self.dashes)"), "{module}");
}

#[test]
fn override_keys_escape_brackets_and_backslashes() {
    let contract = with_arguments([required("]\\", string())]);

    assert_rejected_at(&contract, "functions[events:list].arguments[\\]\\\\]");

    let module =
        generate_with_names(&contract, "'functions[events:list].arguments[\\]\\\\]' = \"odd\"");
    assert!(module.contains("pub odd: String"), "{module}");
}

#[test]
fn every_unsupported_shape_is_reported() {
    let contract = Contract::new()
        .function(query("events:first", [required("value", tuple([]))], null()))
        .function(query("events:second", [required("value", union([dynamic(), string()]))], null()))
        .named("Pair", union([array(string()), array(float64())]));

    let generated = generate(&contract.json());

    generated.reported("functions[events:first].arguments[value]");
    generated.reported("functions[events:second].arguments[value]");
    generated.reported("types[Pair]");
}
