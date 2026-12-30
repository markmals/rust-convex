//! Typed calls from Rust to a Convex backend, generated from the backend's contract.
//!
//! `rust-convex` has two parts:
//!
//! - **This library**: a lossless codec for Convex values ([`Value`], [`Encode`], [`Decode`]),
//!   table-typed document IDs ([`Id`]), the request traits generated code implements
//!   ([`QueryRequest`], [`MutationRequest`], [`ActionRequest`]), and a stateless HTTP
//!   [`Client`] for Convex's query, mutation, and action endpoints.
//! - **`convex-rust-codegen`**, built with the `codegen` feature: reads the `convex-contract.json`
//!   that [convex-contract-exporter](https://github.com/proj-theseus/convex-contract-exporter) writes
//!   from a backend, and writes one Rust module with a request struct per public function and a
//!   type per argument, result, and table document.
//!
//! A generated request fixes its function path, kind, arguments, and result, so the compiler
//! rejects a missing argument, an ID from the wrong table, or a mutation passed to
//! [`Client::query`]:
//!
//! ```ignore
//! use rust_convex::Client;
//!
//! use crate::convex_api::events;
//!
//! let client = Client::new("https://happy-otter-123.convex.cloud")?.with_auth_token(token);
//! let results = client.query(&events::Search { trip_id, text: "museum".to_owned() }).await?;
//! for event in results {
//!     client
//!         .mutation(&events::SetStatus { event_id: event.id, status: events::set_status::Status::Completed })
//!         .await?;
//! }
//! ```
//!
//! # Wire fidelity
//!
//! The codec keeps every distinction Convex makes. Int64 and Float64 are different types
//! (`i64`, `f64`); bytes are `Vec<u8>`; NaN, the infinities, and negative zero survive; and an
//! absent object key is different from `null`:
//!
//! | Field                  | Rust type          | `None` / `Omitted` on the wire |
//! | ---------------------- | ------------------ | ------------------------------ |
//! | required, nullable     | `Option<T>`        | `null`                         |
//! | optional               | `Option<T>`        | key left out                   |
//! | optional and nullable  | [`Field<Option<T>>`](Field) | key left out; `Value(None)` is `null` |
//!
//! Static types describe the contract a module was generated from, not the deployment a client
//! talks to: a deployment that has drifted fails at run time with [`Error::Decode`].

mod client;
mod codec;
mod error;
mod id;
mod json;
mod object;
mod request;
mod value;

pub use client::{ApplicationError, Client, ClientBuildError, Error, TransportError};
pub use codec::{Decode, Encode, ObjectKey};
pub use error::{DecodeError, EncodeError, PathSegment};
pub use id::{Id, Table};
pub use object::{Field, ObjectDecoder, ObjectEncoder};
pub use request::{ActionRequest, MutationRequest, QueryRequest, Request};
pub use value::{Value, ValueKind};

// The README's examples run as doctests, so the front page cannot drift from the API.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
