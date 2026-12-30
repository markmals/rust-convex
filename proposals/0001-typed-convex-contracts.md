---
id: proposal.0001
title: Typed Convex Contracts for Rust
authors: [Claude Code agent]
status: implemented
pull-request: https://github.com/markmals/rust-convex/pull/1
issues: []
supersedes: []
---

# Typed Convex Contracts for Rust

## Summary

Generate Rust request, result, and document-ID types from a backend-exported `convex-contract.json`, and call them through a small, stateless HTTP client for Convex queries, mutations, and actions. A faithful Convex value codec preserves presence, Int64, bytes, and special floats; unsupported contract shapes fail generation.

## Motivation

Field Guide is building an agent-first command-line interface in Rust that reads and changes trips and events in its Convex backend. Every invocation is a short-lived process: it authenticates with a bearer token, makes one or a few calls, prints a result, and exits. Today a Rust program can only reach Convex by writing function paths as strings, building argument maps by hand, and choosing a response type it hopes matches the backend. The compiler connects none of those choices: a renamed function, a missing argument, an ID from the wrong table, or a stale result type compiles and fails only at run time, often in front of an agent that cannot tell a contract mismatch from a real error.

Field Guide's Apple apps already avoid this with [swift-convex](https://github.com/proj-theseus/swift-convex), which generates Swift types from the contract that [convex-contract-exporter](https://github.com/proj-theseus/convex-contract-exporter) derives from the backend's TypeScript. The same backend contract exists, at [`contracts/convex-contract.json`](https://github.com/markmals/field-guide/blob/main/contracts/convex-contract.json) in Field Guide, but no Rust tool consumes it. The official [`convex` Rust crate](https://docs.rs/convex) is untyped (`BTreeMap<String, Value>` arguments, `FunctionResult` values) and opens a WebSocket sync connection per client, which a one-shot command pays for on every run.

## Domain grounding

### Established context

- **Contract format.** Format version 1 is specified in swift-convex's [contract format guide](https://github.com/proj-theseus/swift-convex/blob/main/guides/contract-format.md) and produced by convex-contract-exporter 0.1.0 (TypeScript 5.9.3, Convex 1.50.0). It records functions (path, module, name, kind, argument object, result shape, type source, source location), tables with document shapes, named types, and shapes whose optionality (a field property) and nullability (a union with `null`) are independent. Literal Int64 values use the `{"$integer": "<base64>"}` envelope.
- **Convex values.** Convex distinguishes Float64 from Int64 (signed 64-bit), supports bytes and every IEEE 754 double including NaN, infinities, and negative zero, and distinguishes a missing field from `null` ([Data Types](https://docs.convex.dev/database/types)). Functions that return `undefined` return `null` to clients. Object field names must not start with `$`; record keys must be nonempty ASCII not starting with `$` or `_`.
- **HTTP API.** Deployments expose `POST /api/query`, `/api/mutation`, and `/api/action`, optionally authenticated with `Authorization: Bearer <token>` ([HTTP API](https://docs.convex.dev/http-api/)). The documented `json` format is lossy: it "uses overlapping representation for several data types in output" (Int64 as a base-10 string, bytes as base64 strings).
- **The official HTTP client.** convex-js's [`ConvexHttpClient`](https://github.com/get-convex/convex-js/blob/main/src/browser/http_client.ts) sends `{"path", "format": "convex_encoded_json", "args": [<encoded args>]}` to the same endpoints. A response is a JSON object with `status: "success"` and `value`, or `status: "error"` with `errorMessage` and, for a thrown `ConvexError`, `errorData`; both values use Convex-encoded JSON. A function failure arrives with HTTP status 560 (`STATUS_CODE_UDF_FAILED`); any other non-success status carries a plain error body.
- **Convex-encoded JSON.** `convexToJson`/`jsonToConvex` in convex-js define the encoding: JSON numbers are Float64; Int64 is `{"$integer": base64(8 bytes, little-endian)}`; NaN, ±infinity, and −0 are `{"$float": base64(8 bytes, little-endian)}`, and a `$float` envelope holding any other value is rejected; bytes are `{"$bytes": base64}`; any other object key beginning with `$` is rejected.
- **Rust conventions.** The [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/naming.html) name types in UpperCamelCase with acronyms as single words (`Uuid`, not `UUID`) and fields and modules in snake_case. Library errors are concrete types implementing `std::error::Error`. `reqwest` with `rustls` provides an HTTP client without OpenSSL.

### Relevant constraints and principles

- [VISION.md](../VISION.md): fidelity before convenience, one source of truth, exact names on the wire, a small runtime, visible limits.
- The contract is the only input to generation. Generation needs neither Node, a deployment, nor credentials, and runs in CI.
- Field Guide's `mise run contract:check` already fails when the exported contract or generated Swift is stale; generated Rust needs the same drift check.
- Generated source is compiled into consumer crates that run rustfmt, Clippy with `-D warnings`, and rustdoc. It must not be rewritten by formatters and must not depend on where the consumer mounts it.

### Quality bar

For every supported contract, the request type fixes the function path, kind, arguments, and output at compile time: a missing argument, a wrong field type, another table's ID, or a mutation passed to `query` does not compile. Every wire distinction survives a round trip. Every unsupported shape produces a diagnostic naming its contract path and backend source, never an approximate Rust type. Generation is deterministic, and its drift check passes only for byte-identical output.

### Remaining uncertainty

None that blocks implementation. The HTTP status for argument-validation failures (560 with a function error, or 400) does not change the design: both map to defined error variants.

## Existing baseline

The repository was started from the `cargo-package` template at revision `6bc6386da8def2c3e841ef584d3143572952f89b` with its example library removed; there is no Rust API to migrate.

swift-convex 0.1.0 is the closest baseline and the design this proposal follows. Preserve:

- Its reading of format version 1: strict members, every reference resolved, recursive named types rejected, duplicate functions/tables/types/fields rejected, table documents checked for `_id` and `_creationTime`, and the `_storage` table accepted for IDs.
- Its lowering rules: union flattening and deduplication, null extraction into nullability, literal unions, discriminated object unions decided by a required literal field, disjoint unions proved by wire kind, record keys limited to strings, IDs, and string literals, and rejection of any union that would make decoding guess.
- Its presence semantics, its rendered contract paths (`functions[events:list].arguments[tripId]`) as diagnostic locations and name-override keys, and its collision diagnostics instead of numeric suffixes.
- Its generated shape: one request type per function binding path, kind, arguments, and output; documented declarations; exact wire keys.

Incidental to Swift and not carried over: the UniFFI/Rust runtime bridge, WebSocket subscriptions and Observation models, SwiftPM plugins, acronym normalization (`channelID`), and Swift-specific reserved names. The exporter's [fixture backend contract](https://github.com/proj-theseus/convex-contract-exporter/blob/main/fixtures/backend/contract.json) is a real exporter output covering every value kind and is reused as a fixture.

## Proposed solution

One crate, `rust-convex` (`rust_convex` in code), provides the value codec, the request traits, and the HTTP client. Its `codegen` feature builds the `convex-rust-codegen` binary, which turns a contract into one checked-in Rust module.

```text
backend: convex/ → convex-contract-export → contracts/convex-contract.json
Rust:    convex-rust.toml + contract → convex-rust-codegen → src/convex_api.rs (checked in)
         convex-rust-codegen --check → exit 1 when src/convex_api.rs is stale
runtime: convex_api::events::List { .. } → Client::query → POST /api/query → convex_api::events::list::Output
```

A Field Guide command then reads:

```rust
use std::time::Duration;

use field_guide_api::convex_api::{events, trips};
use rust_convex::Client;

let client = Client::new(&deployment_url)?
    .with_auth_token(access_token)
    .with_timeout(Duration::from_secs(30));

let Some(trip) = client.query(&trips::Get { trip_id: trip_id_text }).await? else {
    return Err(NotFound.into());
};
for event in client.query(&events::Search { trip_id: trip.id.clone(), text: "museum".into() }).await? {
    client
        .mutation(&events::SetStatus {
            event_id: event.id,
            status: events::set_status::Status::Completed,
        })
        .await?;
}
```

`events::SetStatus` fixes the path `events:setStatus`, the mutation kind, and the `()` output of a `null` result. `event_id` is an `Id<tables::Events>`: passing the trip's `Id<tables::Trips>`, omitting `status`, or passing the request to `query` does not compile.

## Detailed design

The current sources this change creates are the library's rustdoc (the API contract), [`guides/contract-format.md`](../guides/contract-format.md) (format v1 as this generator reads it, plus the generator's configuration, naming, and supported shapes), [`guides/using-rust-convex.md`](../guides/using-rust-convex.md) (the workflow), `README.md`, and `AGENTS.md`. Format v1 itself stays owned by swift-convex's contract format guide; this repository's guide links it and states only how Rust generation reads and maps it.

### 1. Package

- Crate `rust-convex`, library `rust_convex`, edition 2024, `rust-version` equal to the pinned toolchain. `cargo info rust-convex` reported "could not find" on 2026-12-23, so the name is free on crates.io; no renaming is needed.
- Dependencies: `serde` (derive), `serde_json` with `float_roundtrip` (exact Float64 parsing), `base64`, and `reqwest` with `default-features = false` and `rustls` only. Dependency types never appear in public signatures, so their major versions are not part of this crate's contract.
- Feature `codegen` (off by default) enables the `convex-rust-codegen` binary (`required-features = ["codegen"]`) and its `toml` dependency. Library users compile none of the generator.
- The repository stays private and unlicensed until Mark makes it public; distribution is a Git dependency on a release tag. Publishing to crates.io is a separate, later decision.

### 2. Values and wire encoding

- `Value` is a closed enum: `Null`, `Boolean(bool)`, `Int64(i64)`, `Float64(f64)`, `String(String)`, `Bytes(Vec<u8>)`, `Array(Vec<Value>)`, `Object(BTreeMap<String, Value>)`. `ValueKind` names the eight wire kinds.
- `Value::from_json(&str)` parses Convex-encoded JSON in one pass: JSON numbers are Float64 (including `-0`); a single-key object `$integer` (exactly 8 bytes), `$float` (exactly 8 bytes, holding NaN, ±infinity, or −0 only), or `$bytes` is decoded; any other `$`-prefixed key, duplicate key, or non-canonical base64 is a `DecodeError`.
- `Value::to_json()` writes Convex-encoded JSON with sorted object keys: finite non-negative-zero floats as JSON numbers, other floats as `$float`, Int64 as `$integer`, bytes as `$bytes`. An object key beginning with `$` is an `EncodeError` naming its path, because it would be read as an envelope.
- `Encode` (`fn encode(&self) -> Value`) and `Decode` (`fn decode(Value) -> Result<Self, DecodeError>`) are the codec traits. Implementations: `bool`, `i64`, `f64`, `String`, `Vec<u8>` (bytes), `()` (only `null`), `Value` (anything), `Id<T>`, `Option<T>` (`null` ↔ `None`), `Vec<T>` (arrays), `BTreeMap<K, V>` (records, keys through `ObjectKey`), and tuples of 1 to 12 elements (fixed-length arrays). Decoding never coerces between kinds: a JSON number is never an Int64, a string is never bytes.
- `DecodeError` carries the wire path of the failure (`page[3].place.latitude`) and the reason; `EncodeError` carries the path of the invalid key.
- `Id<T: Table>` wraps the document ID string, branded by a generated table marker; `Id::new_unchecked` is the only constructor outside decoding and checks nothing. IDs of different tables are different types.
- `Field<T>` (`Omitted` or `Value(T)`, default `Omitted`) expresses optional nullable fields.
- `ObjectEncoder` and `ObjectDecoder` are the public helpers generated code uses to write and read object fields with explicit presence (`required`, `optional`, `field`); unknown keys in decoded objects are ignored so additive server fields do not break clients.

| Contract position                    | Rust type                               | Wire behavior                                                        |
| ------------------------------------ | --------------------------------------- | -------------------------------------------------------------------- |
| required `T`                         | `T`                                     | key must be present                                                  |
| required `T \| null`                 | `Option<T>`                             | `None` sends `null`; a missing key is rejected                       |
| optional `T` (non-nullable)          | `Option<T>`                             | `None` omits the key; an explicit `null` is rejected                 |
| optional `T \| null`                 | `Field<Option<T>>`                      | `Omitted`, `Value(None)` (`null`), and `Value(Some(_))` are distinct |
| `string`, `boolean`                  | `String`, `bool`                        |                                                                      |
| `float64` / `int64`                  | `f64` / `i64`                           | `int64` with `semantic: "commitTimestamp"` is an `i64` (nanoseconds) |
| `bytes`                              | `Vec<u8>`                               |                                                                      |
| `null` (alone)                       | `()`                                    | accepts only `null`, including a backend `void` result               |
| `id` of table `t`                    | `Id<tables::T>`                         | the ID string                                                        |
| `array`, `tuple`, `record`           | `Vec<T>`, `(A, B, …)`, `BTreeMap<K, V>` | records are objects keyed by `String`, `Id<_>`, or a literal enum    |
| `object`                             | generated struct                        | exact wire keys                                                      |
| literal / literal union              | generated fieldless enum                | only the listed literals                                             |
| discriminated or wire-disjoint union | generated enum                          | selected by literal field or wire kind; unknown tags rejected        |
| `dynamic`                            | `Value`                                 | explicitly unchecked                                                 |

### 3. Requests

- `Request: Encode` has `const PATH: &'static str` and `type Output: Decode`; `QueryRequest`, `MutationRequest`, and `ActionRequest` mark the kind. Generated code implements them; a handwritten implementation is an explicit, unchecked trust boundary.
- A request's `encode` produces its argument object; constructing one performs no I/O.

### 4. HTTP client

- `Client::new(deployment_url)` validates an absolute `http` or `https` URL without query or fragment and builds a `reqwest` client; trailing slashes are ignored and a path prefix is kept. Failure is a `ClientBuildError`.
- `with_auth_token(token)` and `without_auth_token()` return the client with or without `Authorization: Bearer <token>`; `with_timeout(duration)` sets a deadline for each whole call (connection, request, and response body). The default is no deadline, because Convex actions may run for minutes. Clones share one connection pool. The token never appears in `Debug` output or errors.
- `query`, `mutation`, and `action` are `async` and accept only their kind of request. Each posts `{"path": PATH, "format": "convex_encoded_json", "args": [<arguments>]}` to `/api/query`, `/api/mutation`, or `/api/action` with `Content-Type: application/json` and a `User-Agent` naming this crate and version.
- A 2xx or 560 response must be a JSON object with `status`. `success` decodes `value` into `Output`. `error` with `errorData` is `Error::Application` (message and data as a `Value`, decodable to any `Decode` type); `error` without it is `Error::Function`.
- Any other status is `Error::Http` with the status and, when the body is Convex's `{"code", "message"}` JSON, those fields; otherwise the body text, truncated to 4 KiB.
- Connection, TLS, timeout, and body-transfer failures are `Error::Transport`, which reports whether it was a timeout or a connection failure. A body that is not a Convex function response is `Error::InvalidResponse`. A value that does not match `Output` is `Error::Decode` with the wire path. An argument that cannot be encoded is `Error::Encode`, and nothing is sent.
- `Error` is `#[non_exhaustive]`, every variant names the function path, and none contains argument values or the token. `logLines` are not surfaced: the library never prints.

### 5. Generator

- **Input.** `convex-rust-codegen --config <convex-rust.toml> [--output <path>] [--check]`, or `--contract <path> --output <path> [--check]` without a configuration. The TOML configuration has `contract` and `output` (paths relative to the configuration file) and an optional `[names]` table mapping rendered contract paths to Rust identifiers. Unknown keys, missing keys, and absolute paths are configuration errors.
- **Reading.** The contract is validated exactly as the [contract format guide](../guides/contract-format.md) states, collecting every diagnostic before failing. Diagnostics print as `<file>: error: <contract path>: <message> (defined at <source>)`, sorted deterministically.
- **Output.** One Rust module, written atomically (sibling temporary file, then rename) only when every input is valid and the contents differ, so an unchanged file keeps its modification time. `--check` writes nothing and exits 1 when the file is missing or differs. Exit codes: 0 success, 1 invalid input or drift, 64 usage error.
- **Shape of the module.** The file starts with a comment naming the contract provenance and `#![cfg_attr(rustfmt, rustfmt::skip)]`, so formatters leave the byte-exact output alone. Inside: `tables` (one uninhabited marker per table implementing `Table`, plus `_storage` when referenced, with each table's `Document` in `tables::<table>`), `types` (named types), and one module per backend module path (`events`, `admin::users`). Each function becomes a request struct (`events::List`) with public fields, and its argument and output types live in the sibling module `events::list` (`events::list::Output`, `events::list::PaginationOpts`). Every struct or enum with nested types gets a sibling snake_case module for them. References between generated items are relative (`super::super::tables::Trips`), so the module works wherever it is mounted. Paths into this crate are written `::rust_convex::…`; `Option`, `String`, `Vec`, and `Result` come from the prelude and are reserved as generated type names.
- **Naming.** Types and variants are UpperCamelCase, fields and modules snake_case, split at separators and case changes, with acronyms as words (`channelId` → `channel_id`, `HTTPServer` → `HttpServer`). Rust keywords become raw identifiers (`r#type`); names that cannot be raw (`self`, `super`, `crate`, `Self`) and names with no ASCII letters or digits require a `[names]` override. A name starting with a digit is prefixed with `_`. Collisions, including a generated module path colliding with a function's type module, are diagnostics naming both contract paths; an unused override is an error.
- **Derives.** Structs and data-carrying enums derive `Debug`, `Clone`, `PartialEq`; literal enums also derive `Copy`, `Eq`, `Hash`, `PartialOrd`, `Ord`, and single-literal enums derive `Default`. Every public item has documentation stating its backend origin, presence, and units where known.
- **Unsupported shapes** fail with a diagnostic: overlapping unions (same wire kind without distinct literals or a distinguishing required literal field), unions containing `dynamic` or a nullable named type alongside other variants, record keys that mix IDs with other keys, tuples of zero or more than 12 elements, and every shape format v1 already rejects.

### 6. Verification

- Unit tests beside the code for the codec, IDs, presence helpers, and client response mapping; doctests on public items.
- Integration tests against a local fake HTTP server for request shape, headers, authentication, every response category, deadlines, and connection failure.
- Generator tests: one test per diagnostic code and unsupported shape, configuration and usage errors, write/unchanged/check behavior, and determinism. Checked-in generated modules for a synthetic edge-case contract and the exporter's fixture contract are compiled into the test suite, exercised by round-trip tests, linted by Clippy with `-D warnings`, and drift-checked with `--check`.
- `consumer/` generates its module with the packaged generator, compiles and tests it against the packaged library, and uses `trybuild` to prove that a missing argument, a wrong argument type, another table's ID, and a request of the wrong kind fail to compile.
- Field Guide's contract is private and is not committed here. `mise run verify:field-guide` generates a module from it (path from `FIELD_GUIDE_CONTRACT`, defaulting to the sibling checkout), then builds it with Clippy `-D warnings` and a smoke test in a scratch crate under `target/`.
- The template's tasks gain `--all-features` for `test` and Clippy so the generator is built and linted by the gate.

## Compatibility

No compatibility impact: there are no existing users. The format version is the compatibility boundary with the exporter and swift-convex; an unknown format version fails before generation. Type safety is relative to the generated snapshot: a deployment that no longer matches it fails at run time with `Error::Decode`, `Error::Function`, or `Error::Http`.

## Implications on adoption

A Rust consumer adds `rust-convex` as a Git dependency on a release tag, installs the generator with `cargo install --git https://github.com/markmals/rust-convex --tag <tag> --features codegen --locked rust-convex`, adds a `convex-rust.toml`, checks in the generated module, and runs `convex-rust-codegen --check` beside the exporter's `--check`. The runtime needs a Tokio runtime (reqwest's requirement). Adoption is reversible: removing the module and dependency leaves no other trace.

## Scope

- The value codec, IDs, presence helpers, request traits, and HTTP client described above.
- The `convex-rust-codegen` binary with configuration, validation, generation, and drift checking.
- Guides, README, rustdoc, tests, consumer verification, and the Field Guide verification task.

### Out of scope

- WebSocket subscriptions, live queries, and optimistic updates — one-shot HTTP covers the first consumer; a synchronizing runtime is a separate decision recorded in [VISION.md](../VISION.md).
- Build-script generation into `OUT_DIR` — checked-in generation is what Field Guide's drift check needs.
- HTTP actions, internal functions, admin keys, and `/api/run` — they are not part of the client-callable contract.
- Retries and token refresh — whether a call may be retried, and how a token is renewed, belong to the application.
- Publishing to crates.io and adding a license — they follow Mark making the repository public.

## Preview

- Artifact: the pull request branch as a Git dependency (`rust-convex = { git = "https://github.com/markmals/rust-convex", branch = "0001-typed-convex-contracts" }`) and the generator installed from it with `cargo install --git … --branch … --features codegen rust-convex`.
- Reason: a private library's cheapest realistic prerelease is a Git dependency; a consumer exercises exactly what it will use after release. After merge, release tag `v0.1.0` replaces the branch.

## Policies and decisions checked

- `policies/` and `decisions/` contain only their READMEs; no policy or decision applies.
- [AGENTS.md](../AGENTS.md) — the public API is a semver contract (error enums are `#[non_exhaustive]`), consumer tests change with the API, and the private repository carries no license.

## Future directions

- A WebSocket client for live queries, reusing the same request traits and codec.
- Build-script generation for projects that prefer no checked-in source.
- Generated `ConvexError` payload types, if the contract format comes to describe them.

## Alternatives considered

- **Wrap the official `convex` crate.** It reuses Convex's sync engine, but every client opens a WebSocket and its values (`convex::Value` with `i64`/`f64` variants) are untyped; a one-shot command would pay connection setup for each run. Rejected for the minimum; the request traits leave room for it later.
- **Generate from `npx convex function-spec` or OpenAPI.** No TypeScript contract tooling is needed, but results inferred from TypeScript are lost without `returns` validators, and Field Guide's functions rely on inference. Rejected in favor of the shared format v1 contract.
- **The documented `json` format.** Simpler payloads, but Int64 and bytes overlap with strings in output. Rejected: fidelity before convenience; `convex_encoded_json` is what the official HTTP client uses.
- **`serde` derives on generated types.** Familiar, but `Option` deserialization conflates a missing key with `null`, and envelopes and discriminated unions need custom code anyway. Rejected in favor of explicit `Encode`/`Decode` implementations through a `Value` tree.
- **Formatting generated code with rustfmt.** The output would match each consumer's style, but would depend on the consumer's rustfmt version, configuration, and edition, so a drift check could fail without a contract change. Rejected in favor of byte-exact output that formatters skip.
- **Two crates (runtime and generator).** Cleaner dependency separation, but two packages, two names, and per-package release tags for one tool. Rejected in favor of one crate with a `codegen` feature.

## Open questions

None. Mark authorized carrying this proposal through implementation, review, merge, and the `0.1.0` release autonomously; that authorization is recorded in the pull request.
