//! A stand-in for a downstream crate: it mounts a module `convex-rust-codegen` generated from the
//! exporter's fixture backend, and its tests use that module and rust-convex's public API as
//! published.

pub mod convex_api;
