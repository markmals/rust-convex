//! `convex-rust-codegen`: generates a Rust module from a Convex contract.
//!
//! It reads only a local configuration and contract, validates and lowers the whole contract,
//! and writes the module atomically, or with `--check` compares without writing. See
//! `guides/contract-format.md` for the behavior this implements.

mod cli;
mod config;
mod contract;
mod json;
mod lower;
mod model;
mod naming;
mod output;
mod render;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cli::{Command, Input, Invocation};
use contract::diagnostic::{Code, Diagnostic, InputFile};

/// The exit status for a usage error, as in BSD's `sysexits.h`.
const USAGE_ERROR: u8 = 64;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&arguments) {
        Ok(Command::Help) => {
            println!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("convex-rust-codegen {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Generate(invocation)) => match run(&invocation) {
            Ok(Some(updated)) => {
                println!("Updated {}", updated.display());
                ExitCode::SUCCESS
            }
            Ok(None) => ExitCode::SUCCESS,
            Err(report) => {
                eprintln!("{report}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("error: {message}\n{}", cli::USAGE);
            ExitCode::from(USAGE_ERROR)
        }
    }
}

/// The input files diagnostics are reported against.
struct Files {
    configuration: Option<PathBuf>,
    contract: Option<PathBuf>,
}

/// Generates, then writes or checks. Returns the output path when it was written.
fn run(invocation: &Invocation) -> Result<Option<PathBuf>, String> {
    let (files, names, configured_output) = resolve_inputs(invocation)?;
    let contract_path = files.contract.clone().unwrap_or_default();
    let output = invocation.output.clone().or(configured_output).ok_or_else(|| {
        let message = "Set `output` in the configuration or pass --output; generation needs a destination file.";
        report(&files, &[Diagnostic::configuration(Code::InvalidConfiguration, message)])
    })?;
    let inputs = [files.contract.as_deref(), files.configuration.as_deref()];
    if let Some(input) =
        inputs.into_iter().flatten().find(|input| output::same_file(input, &output))
    {
        let message =
            format!("The output is the input file {}; choose another output.", input.display());
        return Err(file_error(&output, &message));
    }
    let bytes = std::fs::read(&contract_path).map_err(|error| {
        let diagnostic = Diagnostic::contract(
            Code::UnreadableFile,
            format!("Cannot read the contract: {error}."),
            None,
        );
        report(&files, &[diagnostic])
    })?;
    let source = generate(&bytes, names).map_err(|diagnostics| report(&files, &diagnostics))?;
    let existing = output::existing(&output).map_err(|error| {
        file_error(&output, &format!("Cannot read the existing output: {error}."))
    })?;
    if existing.as_deref() == Some(source.as_bytes()) {
        return Ok(None);
    }
    if invocation.check {
        return Err(file_error(
            &output,
            "The generated Rust is out of date with the Convex contract; run convex-rust-codegen to update it.",
        ));
    }
    output::replace(&output, &source)
        .map_err(|error| file_error(&output, &format!("Cannot write the output: {error}.")))?;
    Ok(Some(output))
}

type ResolvedInputs = (Files, BTreeMap<String, String>, Option<PathBuf>);

fn resolve_inputs(invocation: &Invocation) -> Result<ResolvedInputs, String> {
    match &invocation.input {
        Input::Contract(contract) => Ok((
            Files { configuration: None, contract: Some(contract.clone()) },
            BTreeMap::new(),
            None,
        )),
        Input::Configuration(path) => {
            let files = Files { configuration: Some(path.clone()), contract: None };
            let configuration =
                config::read(path).map_err(|diagnostics| report(&files, &diagnostics))?;
            let files =
                Files { configuration: Some(path.clone()), contract: Some(configuration.contract) };
            Ok((files, configuration.names, configuration.output))
        }
    }
}

/// Reads, validates, lowers, and renders a contract.
fn generate(contract: &[u8], names: BTreeMap<String, String>) -> Result<String, Vec<Diagnostic>> {
    let contract = contract::read(contract)?;
    let module = lower::lower(&contract, lower::NameOverrides::new(names))?;
    Ok(render::render(&module))
}

/// Compiler-style `<file>: error: <diagnostic>` lines, one per diagnostic.
fn report(files: &Files, diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let file = match diagnostic.file {
                InputFile::Configuration => {
                    files.configuration.as_ref().or(files.contract.as_ref())
                }
                InputFile::Contract => files.contract.as_ref(),
            };
            let prefix = file
                .map(|file| file.display().to_string())
                .unwrap_or_else(|| "convex-rust-codegen".to_owned());
            format!("{prefix}: error: {}", single_line(&diagnostic.to_string()))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `text` with control characters escaped, so a backend name holding a line break cannot split
/// one diagnostic across lines.
fn single_line(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() {
                character.escape_debug().to_string()
            } else {
                character.to_string()
            }
        })
        .collect()
}

fn file_error(path: &Path, message: &str) -> String {
    format!("{}: error: {message}", path.display())
}
