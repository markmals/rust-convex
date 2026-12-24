//! `convex-rust.toml`: where the contract is, where the module goes, and Rust name overrides.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::contract::diagnostic::{Code, Diagnostic};

/// A validated configuration with paths resolved against the configuration file's directory.
#[derive(Debug)]
pub(crate) struct Configuration {
    pub(crate) contract: PathBuf,
    pub(crate) output: Option<PathBuf>,
    pub(crate) names: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfiguration {
    contract: String,
    output: Option<String>,
    #[serde(default)]
    names: BTreeMap<String, String>,
}

/// Reads and validates the configuration at `path`.
pub(crate) fn read(path: &Path) -> Result<Configuration, Vec<Diagnostic>> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        vec![Diagnostic::configuration(
            Code::UnreadableFile,
            format!("Cannot read the configuration: {error}."),
        )]
    })?;
    let raw: RawConfiguration = toml::from_str(&text).map_err(|error| {
        let message = error.to_string().trim_end().replace('\n', " ");
        vec![Diagnostic::configuration(Code::InvalidConfiguration, message)]
    })?;
    let directory = path.parent().unwrap_or(Path::new(""));
    let mut diagnostics = Vec::new();
    let contract = relative_path(directory, "contract", &raw.contract, &mut diagnostics);
    let output =
        raw.output.and_then(|output| relative_path(directory, "output", &output, &mut diagnostics));
    match contract {
        Some(contract) if diagnostics.is_empty() => {
            Ok(Configuration { contract, output, names: raw.names })
        }
        _ => Err(diagnostics),
    }
}

fn relative_path(
    directory: &Path,
    key: &str,
    value: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<PathBuf> {
    let problem = if value.is_empty() {
        Some(format!("`{key}` must be a nonempty path."))
    } else if Path::new(value).is_absolute() || value.starts_with('~') {
        Some(format!("`{key}` must be relative to the configuration file."))
    } else {
        None
    };
    match problem {
        Some(message) => {
            diagnostics.push(Diagnostic::configuration(Code::InvalidConfiguration, message));
            None
        }
        None => Some(directory.join(value)),
    }
}
