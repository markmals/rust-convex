//! Command-line usage: exit status 64 with usage on stderr, and `--help` and `--version`.

use std::ffi::OsStr;

use crate::support::shapes::sample;
use crate::support::{Scratch, codegen};

/// Usage names every option, so a usage error shows how to invoke the command.
fn assert_usage(text: &str) {
    for option in ["--config", "--contract", "--output", "--check"] {
        assert!(text.contains(option), "usage does not mention {option}: {text}");
    }
}

/// Runs `arguments` beside a valid contract and configuration, asserts a usage error, and
/// asserts that nothing was written.
fn assert_usage_error(arguments: &[&str]) {
    let scratch = Scratch::new();
    scratch.write("convex-contract.json", &sample().json());
    scratch.write("convex-rust.toml", "contract = \"convex-contract.json\"\noutput = \"api.rs\"\n");
    let forwarded: Vec<&dyn AsRef<OsStr>> =
        arguments.iter().map(|argument| argument as &dyn AsRef<OsStr>).collect();

    let outcome = codegen(scratch.path(), &forwarded);

    assert_eq!(outcome.code, Some(64), "{arguments:?} is not a usage error: {outcome:#?}");
    assert_eq!(outcome.stdout, "", "{outcome:#?}");
    assert_usage(&outcome.stderr);
    assert_eq!(scratch.entries(""), ["convex-contract.json", "convex-rust.toml"]);
}

#[test]
fn no_arguments_is_a_usage_error() {
    assert_usage_error(&[]);
    assert_usage_error(&["--check"]);
}

#[test]
fn an_unknown_argument_is_a_usage_error() {
    assert_usage_error(&["--config", "convex-rust.toml", "--frobnicate"]);
    assert_usage_error(&["--config", "convex-rust.toml", "extra.json"]);
}

#[test]
fn config_and_contract_together_is_a_usage_error() {
    assert_usage_error(&[
        "--config",
        "convex-rust.toml",
        "--contract",
        "convex-contract.json",
        "--output",
        "api.rs",
    ]);
}

#[test]
fn contract_without_output_is_a_usage_error() {
    assert_usage_error(&["--contract", "convex-contract.json"]);
    assert_usage_error(&["--contract", "convex-contract.json", "--check"]);
}

#[test]
fn an_option_given_twice_is_a_usage_error() {
    assert_usage_error(&["--config", "convex-rust.toml", "--config", "convex-rust.toml"]);
    assert_usage_error(&[
        "--contract",
        "convex-contract.json",
        "--output",
        "api.rs",
        "--output",
        "other.rs",
    ]);
}

#[test]
fn an_option_missing_its_value_is_a_usage_error() {
    assert_usage_error(&["--config"]);
    assert_usage_error(&["--contract", "convex-contract.json", "--output"]);
}

#[test]
fn help_prints_usage_to_stdout() {
    let scratch = Scratch::new();
    for flag in ["--help", "-h"] {
        let outcome = codegen(scratch.path(), &[&flag]);
        outcome.assert_code(0);
        assert_eq!(outcome.stderr, "", "{outcome:#?}");
        assert_usage(&outcome.stdout);
    }
}

#[test]
fn version_prints_the_package_version() {
    let scratch = Scratch::new();
    for flag in ["--version", "-V"] {
        let outcome = codegen(scratch.path(), &[&flag]);
        outcome.assert_code(0);
        assert_eq!(outcome.stdout, format!("convex-rust-codegen {}\n", env!("CARGO_PKG_VERSION")));
        assert_eq!(outcome.stderr, "");
    }
}
