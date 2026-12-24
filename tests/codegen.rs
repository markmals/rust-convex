//! Black-box tests of `convex-rust-codegen` against `guides/contract-format.md`: each runs the
//! binary in a fresh temporary directory and checks its exit status, output, and file effects.

#[path = "codegen_support/mod.rs"]
mod support;

#[path = "codegen/configuration.rs"]
mod configuration;
#[path = "codegen/reading.rs"]
mod reading;
#[path = "codegen/rendering.rs"]
mod rendering;
#[path = "codegen/unsupported.rs"]
mod unsupported;
#[path = "codegen/usage.rs"]
mod usage;
#[path = "codegen/workflow.rs"]
mod workflow;
