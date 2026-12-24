//! `convex-rust.toml`: required keys, relative paths, and `[names]` overrides.

use crate::support::shapes::sample;
use crate::support::{
    CONFIGURATION, Scratch, codegen, configuration_naming, generate_configured, read,
};

/// Asserts a configuration error reported against `config` that mentions `subject`, and that
/// no module was written.
fn assert_configuration_error(scratch: &Scratch, config: &std::path::Path, subject: &str) {
    let outcome = codegen(scratch.path(), &[&"--config", &config]);
    let lines = outcome.diagnostics(config);
    assert!(
        lines.iter().any(|line| line.contains(subject)),
        "no diagnostic mentions `{subject}`: {outcome:#?}"
    );
    assert!(!scratch.join("convex_api.rs").exists(), "a failed run wrote the module");
}

fn configuration_with(scratch: &Scratch, body: &str) -> std::path::PathBuf {
    scratch.write("convex-contract.json", &sample().json());
    scratch.write("convex-rust.toml", body)
}

#[test]
fn a_configuration_without_contract_is_rejected() {
    let scratch = Scratch::new();
    let config = configuration_with(&scratch, "output = \"convex_api.rs\"\n");

    assert_configuration_error(&scratch, &config, "contract");
}

#[test]
fn an_unknown_configuration_key_is_rejected() {
    let scratch = Scratch::new();
    let config = configuration_with(&scratch, &format!("{CONFIGURATION}namespace = \"API\"\n"));

    assert_configuration_error(&scratch, &config, "namespace");
}

#[test]
fn a_contract_that_is_not_a_string_is_rejected() {
    let scratch = Scratch::new();
    let config = configuration_with(&scratch, "contract = 3\noutput = \"convex_api.rs\"\n");

    assert_configuration_error(&scratch, &config, "contract");
}

#[test]
fn an_absolute_contract_path_is_rejected() {
    let scratch = Scratch::new();
    let contract = scratch.write("convex-contract.json", &sample().json());
    let body = format!("contract = '{}'\noutput = \"convex_api.rs\"\n", contract.display());
    let config = scratch.write("convex-rust.toml", &body);

    assert_configuration_error(&scratch, &config, "contract");
}

#[test]
fn an_absolute_output_path_is_rejected() {
    let scratch = Scratch::new();
    let output = scratch.join("convex_api.rs");
    let body = format!("contract = \"convex-contract.json\"\noutput = '{}'\n", output.display());
    let config = configuration_with(&scratch, &body);

    assert_configuration_error(&scratch, &config, "output");
}

#[test]
fn a_configuration_without_output_needs_the_output_option() {
    let scratch = Scratch::new();
    let config = configuration_with(&scratch, "contract = \"convex-contract.json\"\n");

    assert_configuration_error(&scratch, &config, "output");

    let output = scratch.join("convex_api.rs");
    codegen(scratch.path(), &[&"--config", &config, &"--output", &output]).assert_code(0);
    assert!(output.exists());
}

#[test]
fn an_unreadable_configuration_is_reported() {
    let scratch = Scratch::new();
    let missing = scratch.join("missing.toml");
    codegen(scratch.path(), &[&"--config", &missing]).diagnostics(&missing);

    let malformed = configuration_with(&scratch, "contract = \"convex-contract.json\n");
    codegen(scratch.path(), &[&"--config", &malformed]).diagnostics(&malformed);
    assert!(!scratch.join("convex_api.rs").exists());
}

#[test]
fn paths_resolve_relative_to_the_configuration_file() {
    let scratch = Scratch::new();
    scratch.write("backend/contracts/convex-contract.json", &sample().json());
    let config = scratch.write(
        "cli/convex-rust.toml",
        "contract = \"../backend/contracts/convex-contract.json\"\noutput = \"src/convex_api.rs\"\n",
    );
    scratch.write("elsewhere/.keep", "");

    let outcome = codegen(&scratch.join("elsewhere"), &[&"--config", &config]);

    outcome.assert_code(0);
    assert!(scratch.join("cli/src/convex_api.rs").exists(), "{outcome:#?}");
    assert_eq!(scratch.entries("elsewhere"), [".keep"]);
}

#[test]
fn a_name_override_must_be_a_rust_identifier() {
    // `__` is an identifier, but the type module named after it would have no name.
    for value in ["not an identifier", "2Fast", "self", "__"] {
        let scratch = Scratch::new();
        let body = configuration_naming(&[&format!("\"functions[trips:list]\" = \"{value}\"")]);
        let config = configuration_with(&scratch, &body);

        assert_configuration_error(&scratch, &config, "functions[trips:list]");
    }
}

#[test]
fn an_override_that_matches_nothing_is_rejected() {
    let scratch = Scratch::new();
    let body = configuration_naming(&["\"functions[trips:remove]\" = \"RemoveTrip\""]);
    let config = configuration_with(&scratch, &body);

    assert_configuration_error(&scratch, &config, "functions[trips:remove]");
}

#[test]
fn name_overrides_change_only_rust_spelling() {
    let scratch = Scratch::new();
    let body = configuration_naming(&[
        "\"functions[trips:rename]\" = \"RenameTrip\"",
        "\"functions[trips:rename].arguments[tripId]\" = \"trip\"",
    ]);
    let (_, outcome) = generate_configured(&scratch, &sample().json(), &body);
    outcome.assert_code(0);
    let module = read(&scratch.join("convex_api.rs"));

    assert!(module.contains("pub struct RenameTrip {"), "{module}");
    assert!(!module.contains("pub struct Rename {"), "{module}");
    assert!(module.contains("impl ::rust_convex::MutationRequest for RenameTrip {}"), "{module}");
    assert!(module.contains("const PATH: &'static str = \"trips:rename\";"), "{module}");
    assert!(module.contains("pub trip: ::rust_convex::Id<"), "{module}");
    assert!(module.contains("object.required(\"tripId\", &self.trip)"), "{module}");
}
