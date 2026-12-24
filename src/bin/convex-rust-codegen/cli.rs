//! Command-line arguments.

use std::path::PathBuf;

pub(crate) const USAGE: &str = "\
usage: convex-rust-codegen --config <path> [--output <path>] [--check]
       convex-rust-codegen --contract <path> --output <path> [--check]";

/// What the command was asked to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Help,
    Version,
    Generate(Invocation),
}

/// Where generation reads and writes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Invocation {
    pub(crate) input: Input,
    pub(crate) output: Option<PathBuf>,
    pub(crate) check: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Input {
    Configuration(PathBuf),
    Contract(PathBuf),
}

/// Parses the arguments after the program name; an error is a usage message.
pub(crate) fn parse(arguments: &[String]) -> Result<Command, String> {
    let mut configuration = None;
    let mut contract = None;
    let mut output = None;
    let mut check = false;
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--check" => check = true,
            "--config" => set_once(&mut configuration, "--config", remaining.next())?,
            "--contract" => set_once(&mut contract, "--contract", remaining.next())?,
            "--output" => set_once(&mut output, "--output", remaining.next())?,
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    let input = match (configuration, contract) {
        (Some(_), Some(_)) => return Err("--config and --contract cannot be combined".to_owned()),
        (Some(configuration), None) => Input::Configuration(configuration),
        (None, Some(_)) if output.is_none() => {
            return Err("--contract requires --output".to_owned());
        }
        (None, Some(contract)) => Input::Contract(contract),
        (None, None) => return Err("--config or --contract is required".to_owned()),
    };
    Ok(Command::Generate(Invocation { input, output, check }))
}

fn set_once(
    slot: &mut Option<PathBuf>,
    option: &str,
    value: Option<&String>,
) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("{option} was given more than once"));
    }
    match value {
        Some(value) if !value.is_empty() && !value.starts_with("--") => {
            *slot = Some(PathBuf::from(value));
            Ok(())
        }
        _ => Err(format!("{option} requires a path")),
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, Input, Invocation, parse};

    fn arguments(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn reads_a_configuration_invocation() {
        let command = parse(&arguments("--config convex-rust.toml --check"));
        let invocation = Invocation {
            input: Input::Configuration("convex-rust.toml".into()),
            output: None,
            check: true,
        };
        assert_eq!(command, Ok(Command::Generate(invocation)));
    }

    #[test]
    fn rejects_incomplete_and_conflicting_arguments() {
        assert!(parse(&arguments("")).is_err());
        assert!(parse(&arguments("--contract c.json")).is_err());
        assert!(parse(&arguments("--config a --contract b --output c")).is_err());
        assert!(parse(&arguments("--config a --config b")).is_err());
        assert!(parse(&arguments("--config")).is_err());
        assert!(parse(&arguments("--config --check")).is_err());
        assert!(parse(&arguments("--config a extra")).is_err());
    }

    #[test]
    fn help_and_version_win() {
        assert_eq!(parse(&arguments("--config a --help")), Ok(Command::Help));
        assert_eq!(parse(&arguments("-V")), Ok(Command::Version));
    }
}
