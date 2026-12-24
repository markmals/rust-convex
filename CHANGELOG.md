## 0.1.1 (2026-12-24)

### Fixes

#### License rust-convex under the MIT License

The crate's metadata now declares `MIT`, and the package includes the license text.

## 0.1.0 (2026-12-24)

### Features

#### Generate typed Convex requests from a backend contract and call them over HTTP

`convex-rust-codegen`, built with the `codegen` feature, turns the `convex-contract.json` that convex-contract-exporter writes from a Convex backend into one Rust module. Each public function becomes a request struct that fixes its path, kind, arguments, and result, so a missing argument, another table's ID, or a mutation passed to `query` fails to compile. `--check` fails when the checked-in module no longer matches the contract, and contract shapes Rust cannot represent exactly fail generation with their contract path and backend source.

`Client` calls those requests over Convex's HTTP API, one `POST` per call with an optional bearer token and deadline, and returns typed results or a typed `Error`, including the data of a thrown `ConvexError`. The value codec keeps Int64 apart from Float64, bytes apart from strings, NaN and negative zero intact, and a missing field apart from `null`.
