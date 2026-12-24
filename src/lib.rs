//! A compiler-checked contract between Rust programs and a Convex backend.
//!
//! The library is being designed in proposal 0001; it has no public API yet.

// The README's examples run as doctests, so the front page cannot drift from the API.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
