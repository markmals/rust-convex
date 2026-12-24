//! Writing, leaving unchanged, and checking the module; and the repository's own generated
//! modules staying current.

use std::fs;

use crate::support::shapes::{Contract, query, reference, sample, string};
use crate::support::{
    CONFIGURATION, DRIFT_MESSAGE, Scratch, backdate, codegen, generate_configured, modified, read,
    repository_file,
};

#[test]
fn writing_creates_the_output_and_its_directories() {
    let scratch = Scratch::new();
    let configuration = "contract = \"convex-contract.json\"\noutput = \"src/generated/api.rs\"\n";
    let (_, outcome) = generate_configured(&scratch, &sample().json(), configuration);

    let output = scratch.join("src/generated/api.rs");
    outcome.assert_code(0);
    assert_eq!(outcome.stdout, format!("Updated {}\n", output.display()));
    assert_eq!(outcome.stderr, "");
    assert!(read(&output).contains("pub mod tables"));
}

#[test]
fn an_unchanged_module_is_not_rewritten() {
    let scratch = Scratch::new();
    let (config, first) = generate_configured(&scratch, &sample().json(), CONFIGURATION);
    first.assert_code(0);
    let output = scratch.join("convex_api.rs");
    let written = read(&output);
    let backdated = backdate(&output);

    codegen(scratch.path(), &[&"--config", &config]).assert_silent_success();

    assert_eq!(modified(&output), backdated, "an unchanged module was rewritten");
    assert_eq!(read(&output), written);
}

#[test]
fn a_changed_contract_rewrites_the_module() {
    let scratch = Scratch::new();
    let (config, first) = generate_configured(&scratch, &sample().json(), CONFIGURATION);
    first.assert_code(0);
    let output = scratch.join("convex_api.rs");
    let before = read(&output);

    let changed = sample().function(query("trips:search", [], string()));
    scratch.write("convex-contract.json", &changed.json());
    let second = codegen(scratch.path(), &[&"--config", &config]);

    second.assert_code(0);
    assert_eq!(second.stdout, format!("Updated {}\n", output.display()));
    let after = read(&output);
    assert_ne!(after, before);
    assert!(after.contains("\"trips:search\""));
}

#[test]
fn check_passes_silently_when_the_module_is_current() {
    let scratch = Scratch::new();
    let (config, first) = generate_configured(&scratch, &sample().json(), CONFIGURATION);
    first.assert_code(0);
    let output = scratch.join("convex_api.rs");
    let backdated = backdate(&output);

    codegen(scratch.path(), &[&"--config", &config, &"--check"]).assert_silent_success();

    assert_eq!(modified(&output), backdated);
}

#[test]
fn check_fails_when_the_module_is_missing_and_creates_nothing() {
    let scratch = Scratch::new();
    scratch.write("convex-contract.json", &sample().json());
    let configuration = "contract = \"convex-contract.json\"\noutput = \"src/convex_api.rs\"\n";
    let config = scratch.write("convex-rust.toml", configuration);

    let outcome = codegen(scratch.path(), &[&"--config", &config, &"--check"]);

    let output = scratch.join("src/convex_api.rs");
    outcome.assert_code(1);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, format!("{}: error: {DRIFT_MESSAGE}\n", output.display()));
    assert_eq!(scratch.entries(""), ["convex-contract.json", "convex-rust.toml"]);
}

#[test]
fn check_fails_when_the_module_was_edited_and_leaves_it_alone() {
    let scratch = Scratch::new();
    let (config, first) = generate_configured(&scratch, &sample().json(), CONFIGURATION);
    first.assert_code(0);
    let output = scratch.join("convex_api.rs");
    let edited = format!("{}// a local edit\n", read(&output));
    fs::write(&output, &edited).expect("edit the module");
    let backdated = backdate(&output);

    let outcome = codegen(scratch.path(), &[&"--config", &config, &"--check"]);

    outcome.assert_code(1);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, format!("{}: error: {DRIFT_MESSAGE}\n", output.display()));
    assert_eq!(read(&output), edited);
    assert_eq!(modified(&output), backdated);
    assert_eq!(scratch.entries(""), ["convex-contract.json", "convex-rust.toml", "convex_api.rs"]);
}

#[test]
fn check_compares_byte_for_byte() {
    let scratch = Scratch::new();
    let (config, first) = generate_configured(&scratch, &sample().json(), CONFIGURATION);
    first.assert_code(0);
    let output = scratch.join("convex_api.rs");
    let generated = read(&output);
    let without_final_newline =
        generated.strip_suffix('\n').expect("the module ends with a newline");
    fs::write(&output, without_final_newline).expect("edit the module");

    let outcome = codegen(scratch.path(), &[&"--config", &config, &"--check"]);

    outcome.assert_code(1);
    assert_eq!(outcome.stderr, format!("{}: error: {DRIFT_MESSAGE}\n", output.display()));
    assert_eq!(read(&output), without_final_newline);
}

#[test]
fn contract_and_output_options_work_without_a_configuration() {
    let scratch = Scratch::new();
    let contract = scratch.write("contracts/convex-contract.json", &sample().json());
    let output = scratch.join("api.rs");

    let outcome = codegen(scratch.path(), &[&"--contract", &contract, &"--output", &output]);

    outcome.assert_code(0);
    assert_eq!(outcome.stdout, format!("Updated {}\n", output.display()));
    assert_eq!(outcome.stderr, "");
    let configured = Scratch::new();
    let (_, configured_outcome) = generate_configured(&configured, &sample().json(), CONFIGURATION);
    configured_outcome.assert_code(0);
    assert_eq!(
        read(&output),
        read(&configured.join("convex_api.rs")),
        "the same contract without overrides generates the same module either way"
    );

    codegen(scratch.path(), &[&"--contract", &contract, &"--output", &output, &"--check"])
        .assert_silent_success();
}

#[test]
fn output_option_overrides_the_configured_output() {
    let scratch = Scratch::new();
    scratch.write("convex-contract.json", &sample().json());
    let config = scratch.write("convex-rust.toml", CONFIGURATION);
    let output = scratch.join("elsewhere/api.rs");

    let outcome = codegen(scratch.path(), &[&"--config", &config, &"--output", &output]);

    outcome.assert_code(0);
    assert_eq!(outcome.stdout, format!("Updated {}\n", output.display()));
    assert!(output.exists());
    assert!(!scratch.join("convex_api.rs").exists(), "the configured output was written too");
}

#[test]
fn a_failed_generation_leaves_the_previous_module_untouched() {
    let scratch = Scratch::new();
    let (config, first) = generate_configured(&scratch, &sample().json(), CONFIGURATION);
    first.assert_code(0);
    let output = scratch.join("convex_api.rs");
    let previous = fs::read(&output).expect("read the module");
    let backdated = backdate(&output);

    let invalid = sample().function(query("trips:search", [], reference("Missing")));
    let contract = scratch.write("convex-contract.json", &invalid.json());
    let outcome = codegen(scratch.path(), &[&"--config", &config]);

    outcome.reported(&contract, "functions[trips:search].result");
    assert_eq!(fs::read(&output).expect("read the module"), previous);
    assert_eq!(modified(&output), backdated);
    assert_eq!(
        scratch.entries(""),
        ["convex-contract.json", "convex-rust.toml", "convex_api.rs"],
        "a failed run left a temporary file behind"
    );
}

#[test]
fn an_output_that_is_not_utf8_is_replaced() {
    let scratch = Scratch::new();
    let contract = scratch.write("convex-contract.json", &sample().json());
    let output = scratch.join("api.rs");
    fs::write(&output, b"\xff\xfe not Rust").expect("write the old output");

    let outcome = codegen(scratch.path(), &[&"--contract", &contract, &"--output", &output]);

    outcome.assert_code(0);
    assert!(read(&output).contains("pub mod tables"));
}

#[test]
fn an_output_that_is_an_input_is_refused() {
    let scratch = Scratch::new();
    let (config, _) = generate_configured(&scratch, &sample().json(), CONFIGURATION);
    let contract = scratch.join("convex-contract.json");
    let before = read(&contract);

    for input in [&contract, &config] {
        let outcome = codegen(scratch.path(), &[&"--config", &config, &"--output", input]);

        outcome.assert_code(1);
        assert!(outcome.stderr.contains("choose another output"), "{outcome:#?}");
    }
    assert_eq!(read(&contract), before);
}

#[cfg(unix)]
#[test]
fn writing_through_a_symbolic_link_replaces_the_file_it_points_to() {
    let scratch = Scratch::new();
    let contract = scratch.write("convex-contract.json", &sample().json());
    let target = scratch.write("generated/api.rs", "stale");
    let link = scratch.join("api.rs");
    std::os::unix::fs::symlink(&target, &link).expect("link the output");

    let outcome = codegen(scratch.path(), &[&"--contract", &contract, &"--output", &link]);

    outcome.assert_code(0);
    assert!(fs::symlink_metadata(&link).expect("stat the link").file_type().is_symlink());
    assert!(read(&target).contains("pub mod tables"));
}

#[test]
fn check_reports_an_invalid_contract_instead_of_drift() {
    let scratch = Scratch::new();
    let (config, first) = generate_configured(&scratch, &sample().json(), CONFIGURATION);
    first.assert_code(0);
    let output = scratch.join("convex_api.rs");
    let previous = read(&output);

    let invalid = sample().function(query("trips:search", [], reference("Missing")));
    let contract = scratch.write("convex-contract.json", &invalid.json());
    let outcome = codegen(scratch.path(), &[&"--config", &config, &"--check"]);

    outcome.reported(&contract, "functions[trips:search].result");
    assert!(!outcome.stderr.contains(DRIFT_MESSAGE), "{outcome:#?}");
    assert_eq!(read(&output), previous);
}

#[test]
fn a_successful_write_leaves_no_temporary_files() {
    let scratch = Scratch::new();
    let (config, first) = generate_configured(&scratch, &sample().json(), CONFIGURATION);
    first.assert_code(0);
    let changed = Contract::new().function(query("trips:search", [], string()));
    scratch.write("convex-contract.json", &changed.json());

    codegen(scratch.path(), &[&"--config", &config]).assert_code(0);

    assert_eq!(scratch.entries(""), ["convex-contract.json", "convex-rust.toml", "convex_api.rs"]);
}

#[test]
fn the_checked_in_edge_module_is_current() {
    let config = repository_file("tests/fixtures/edge.toml");
    let scratch = Scratch::new();

    codegen(scratch.path(), &[&"--config", &config, &"--check"]).assert_silent_success();
}

#[test]
fn the_checked_in_consumer_module_is_current() {
    let config = repository_file("consumer/convex-rust.toml");
    let scratch = Scratch::new();

    codegen(scratch.path(), &[&"--config", &config, &"--check"]).assert_silent_success();
}

#[test]
fn generation_is_deterministic() {
    let config = repository_file("tests/fixtures/edge.toml");
    let scratch = Scratch::new();
    let first = scratch.join("first.rs");
    let second = scratch.join("second.rs");

    codegen(scratch.path(), &[&"--config", &config, &"--output", &first]).assert_code(0);
    codegen(scratch.path(), &[&"--config", &config, &"--output", &second]).assert_code(0);

    let first = fs::read(first).expect("read the first module");
    assert_eq!(first, fs::read(second).expect("read the second module"));
    assert_eq!(
        first,
        fs::read(repository_file("tests/generated/edge_api.rs")).expect("read edge_api.rs")
    );
}
