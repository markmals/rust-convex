//! Helpers for the generator's black-box tests: scratch directories, running the binary, and
//! reading its diagnostics.

pub(crate) mod shapes;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

/// A configuration reading `convex-contract.json` and writing `convex_api.rs` beside it.
pub(crate) const CONFIGURATION: &str =
    "contract = \"convex-contract.json\"\noutput = \"convex_api.rs\"\n";

/// [`CONFIGURATION`] with a `[names]` table whose entries are `names`, one per line.
pub(crate) fn configuration_naming(names: &[&str]) -> String {
    format!("{CONFIGURATION}\n[names]\n{}\n", names.join("\n"))
}

/// What `--check` prints for a missing or stale module, after `<output>: error: `.
pub(crate) const DRIFT_MESSAGE: &str = "The generated Rust is out of date with the Convex contract; run convex-rust-codegen to update it.";

/// A fresh directory under the system temporary directory, removed when dropped.
#[derive(Debug)]
pub(crate) struct Scratch {
    root: PathBuf,
}

impl Scratch {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir()
            .join(format!("convex-rust-codegen-test-{}-{serial}", std::process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).expect("remove a stale scratch directory");
        }
        fs::create_dir_all(&root).expect("create a scratch directory");
        Self { root }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.root
    }

    pub(crate) fn join(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// Writes `contents` to `relative`, creating its directories, and returns the full path.
    pub(crate) fn write(&self, relative: &str, contents: &str) -> PathBuf {
        let path = self.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create a scratch subdirectory");
        }
        fs::write(&path, contents).expect("write a scratch file");
        path
    }

    /// The sorted names of the entries directly inside `relative` (`""` for the root).
    pub(crate) fn entries(&self, relative: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.join(relative))
            .expect("list a scratch directory")
            .map(|entry| {
                entry.expect("read a directory entry").file_name().to_string_lossy().into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A modification time far in the past, so a rewrite is visible whatever the clock resolution.
pub(crate) fn backdate(path: &Path) -> SystemTime {
    let past = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(past))
        .expect("backdate a file");
    modified(path)
}

pub(crate) fn modified(path: &Path) -> SystemTime {
    fs::metadata(path).and_then(|metadata| metadata.modified()).expect("read a modification time")
}

pub(crate) fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("read a generated file")
}

/// One finished run of `convex-rust-codegen`.
#[derive(Debug)]
pub(crate) struct Outcome {
    pub(crate) code: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Outcome {
    /// Asserts the exit status, showing both streams when it differs.
    pub(crate) fn assert_code(&self, code: i32) -> &Self {
        assert_eq!(self.code, Some(code), "unexpected exit status: {self:#?}");
        self
    }

    /// Asserts a successful run that printed nothing.
    pub(crate) fn assert_silent_success(&self) {
        self.assert_code(0);
        assert_eq!(self.stdout, "", "stdout: {self:#?}");
        assert_eq!(self.stderr, "", "stderr: {self:#?}");
    }

    /// Asserts a failed run whose every stderr line is a `<file>: error: ` diagnostic, and
    /// returns those lines.
    pub(crate) fn diagnostics(&self, file: &Path) -> Vec<&str> {
        self.assert_code(1);
        assert_eq!(self.stdout, "", "a failed run printed to stdout: {self:#?}");
        let prefix = format!("{}: error: ", file.display());
        let lines: Vec<&str> = self.stderr.lines().filter(|line| !line.is_empty()).collect();
        assert!(!lines.is_empty(), "a failed run reported nothing: {self:#?}");
        for line in &lines {
            assert!(
                line.starts_with(&prefix),
                "`{line}` does not start with `{prefix}`: {self:#?}"
            );
        }
        lines
    }

    /// Asserts a failed run that reported a diagnostic at `contract_path` (or a path inside it)
    /// in `file`, and returns that diagnostic.
    pub(crate) fn reported<'a>(&'a self, file: &Path, contract_path: &str) -> &'a str {
        let prefix = format!("{}: error: {contract_path}", file.display());
        self.diagnostics(file)
            .into_iter()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("no diagnostic starts with `{prefix}`: {self:#?}"))
    }
}

/// Runs the generator in `directory` with `arguments`.
pub(crate) fn codegen(directory: &Path, arguments: &[&dyn AsRef<OsStr>]) -> Outcome {
    let output = Command::new(env!("CARGO_BIN_EXE_convex-rust-codegen"))
        .args(arguments.iter().map(|argument| argument.as_ref()))
        .current_dir(directory)
        .output()
        .expect("run convex-rust-codegen");
    Outcome {
        code: output.status.code(),
        stdout: String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        stderr: String::from_utf8(output.stderr).expect("stderr is UTF-8"),
    }
}

/// A contract written to a scratch directory and generated with `--contract` and `--output`.
#[derive(Debug)]
pub(crate) struct Generated {
    pub(crate) scratch: Scratch,
    pub(crate) contract: PathBuf,
    pub(crate) output: PathBuf,
    pub(crate) outcome: Outcome,
}

impl Generated {
    /// Asserts success and returns the generated module.
    pub(crate) fn module(&self) -> String {
        self.outcome.assert_code(0);
        read(&self.output)
    }

    /// Asserts a failure that wrote nothing and reported a diagnostic at `contract_path`.
    pub(crate) fn reported(&self, contract_path: &str) -> &str {
        let line = self.outcome.reported(&self.contract, contract_path);
        assert!(!self.output.exists(), "a failed run wrote {}", self.output.display());
        line
    }

    /// Asserts a failure that wrote nothing, and returns every diagnostic.
    pub(crate) fn diagnostics(&self) -> Vec<&str> {
        let lines = self.outcome.diagnostics(&self.contract);
        assert!(!self.output.exists(), "a failed run wrote {}", self.output.display());
        lines
    }
}

pub(crate) fn generate(contract: &str) -> Generated {
    let scratch = Scratch::new();
    let contract_path = scratch.write("convex-contract.json", contract);
    let output = scratch.join("convex_api.rs");
    let outcome = codegen(scratch.path(), &[&"--contract", &contract_path, &"--output", &output]);
    Generated { scratch, contract: contract_path, output, outcome }
}

/// Writes `contract` and a configuration with `configuration` as its body, then generates
/// with `--config`. Returns the configuration's path with the outcome.
pub(crate) fn generate_configured(
    scratch: &Scratch,
    contract: &str,
    configuration: &str,
) -> (PathBuf, Outcome) {
    scratch.write("convex-contract.json", contract);
    let config = scratch.write("convex-rust.toml", configuration);
    let outcome = codegen(scratch.path(), &[&"--config", &config]);
    (config, outcome)
}

/// A file in this repository, by its path from the repository root.
pub(crate) fn repository_file(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}
