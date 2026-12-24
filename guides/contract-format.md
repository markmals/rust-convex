---
id: guide.contract-format
title: Generating Rust from a Convex Contract
---

# Generating Rust from a Convex Contract

`convex-rust-codegen` reads a format version 1 `convex-contract.json`, the runtime-neutral contract that [convex-contract-exporter](https://github.com/markmals/convex-contract-exporter) writes from a Convex backend's TypeScript, and writes one Rust module. The format itself is specified in swift-convex's [contract format guide](https://github.com/markmals/swift-convex/blob/main/guides/contract-format.md); this guide states how the Rust generator reads it, what Rust it produces, and which shapes it refuses. The generated code uses this crate's API, documented on its rustdoc pages.

## Running the generator

Install it from this repository with the `codegen` feature:

```sh
cargo install --git https://github.com/markmals/rust-convex --tag v0.1.0 --features codegen --locked rust-convex
```

Then run it with a configuration file, or with paths on the command line:

```sh
convex-rust-codegen --config convex-rust.toml
convex-rust-codegen --config convex-rust.toml --check
convex-rust-codegen --contract contracts/convex-contract.json --output src/convex_api.rs
```

| Option              | Meaning                                                                                      |
| ------------------- | -------------------------------------------------------------------------------------------- |
| `--config <path>`   | The TOML configuration described below. Not combinable with `--contract`.                    |
| `--contract <path>` | The contract to read, when there is no configuration. Requires `--output`.                   |
| `--output <path>`   | The Rust file to write or check. Overrides the configuration's `output`.                     |
| `--check`           | Compare instead of writing. Fails when the file is missing or differs. Never modifies files. |
| `-h`, `--help`      | Print usage.                                                                                 |
| `-V`, `--version`   | Print the generator's version.                                                               |

The command exits 0 after writing the module, finding it unchanged, or passing a check; 1 when an input is invalid or unsupported, or the check finds drift; and 64 for a usage error. It reads only the configuration and the contract: it never runs Node, contacts a deployment, or needs credentials.

The module is written only after the whole contract has been read and generated without a diagnostic. It goes to a temporary file beside the output, which is then renamed over it, so a failed run leaves the previous module untouched. When the output is a symbolic link, the file it points to is replaced and the link is kept. An output that is the contract or the configuration is an error. An unchanged module is not rewritten, so its modification time stays the same. `--check` passes only when the existing file matches byte for byte.

## Configuration

`convex-rust.toml` keeps Rust naming out of the neutral contract:

```toml
contract = "../contracts/convex-contract.json"
output = "src/convex_api.rs"

[names]
"functions[events:list]" = "ListEvents"
"functions[events:list].arguments[tripId]" = "trip"
```

| Key        | Meaning                                                                                          |
| ---------- | ------------------------------------------------------------------------------------------------ |
| `contract` | Required. The contract, relative to the configuration file.                                      |
| `output`   | The Rust file to write, relative to the configuration file. Required unless `--output` is given. |
| `[names]`  | Optional. Rust identifiers for generated declarations, keyed by rendered contract path (below).  |

Paths must be relative. Unknown keys, a missing `contract`, and overrides that are not valid Rust identifiers or contain no ASCII letter or digit are errors. An override that matches no generated declaration is an error, so a stale override cannot linger after the backend renames something. Overrides change Rust spelling only, never function paths or wire keys.

## Reading the contract

The generator reads the document strictly and reports every problem it finds before failing, each as `<file>: error: <contract path>: <message>`, followed by `(defined at <file>:<line>)` when the contract records the backend source of the function involved. Text that is not well-formed JSON, including a number outside the Float64 range, is reported once with its line and column instead. Diagnostics are sorted, so repeated runs print the same report.

- `formatVersion` must be `1`; any other version, or none, is reported alone before anything else is read.
- Every object accepts exactly the members the format defines: unexpected, duplicate, and missing members are errors, as are values of the wrong JSON type.
- `provenance` has four nonempty strings, and `sourceHash` is a 64-digit hexadecimal SHA-256 digest.
- Functions have a nonempty `path`, at least one `module` segment, and a nonempty `name`, and the path is the one Convex derives from them: `<module>:<name>`, or just `<module>` for a default export, with segments joined by `/`; `kind` is `query`, `mutation`, or `action`; `typeSource` is `inferred`, `validator`, or `dynamic`; `arguments` is an object shape; the optional `source` has a repository-relative `file` and a line of at least 1. Two functions may not share a path.
- Tables have a nonempty unique `name` and a `document` shape. Each statically known document variant must be an object whose required `_id` field is that table's ID and whose required `_creationTime` field is a Float64, after resolving named references; `dynamic` documents are accepted.
- Shapes use the kinds the format defines. Unions have at least one variant. Literals are strings, booleans, finite numbers, or a canonical `{"$integer": "<base64 of 8 little-endian bytes>"}` envelope. Record keys are strings, IDs, string literals, or unions of those.
- Every `id` names a table in `tables` or `_storage`; every `ref` names an entry in `types`. Named types that refer to each other in a cycle are reported once per cycle: recursive shapes are unsupported.
- Object fields have unique names that Convex accepts as field names: at most 1024 characters of printable ASCII, not beginning with `$`. String literal record keys follow the same rule. The library's codec refuses other keys in both directions, as the official JavaScript client does, so such a contract could never be called.

Contract paths name declarations by backend name rather than array position: `functions[events:list].arguments[tripId]`, `functions[auth:signIn].result.variants[1][tokens]`, `tables[trips].document`, `types[tables/events]`, and `modules[admin/users]` for a module namespace. `\` and `]` inside a name are escaped with `\`. The same paths are the keys of `[names]`.

## The generated module

The file begins with a comment recording the contract's exporter, Convex, and TypeScript versions and its source hash, followed by `#![cfg_attr(rustfmt, rustfmt::skip)]`: rustfmt, whether run through `cargo fmt` or directly, leaves the generated bytes alone, so formatting never causes a drift check failure. An inner `#![allow(…)]` with a reason then silences the three Clippy lints only backend names and shapes trigger: `module_inception` (a function `users:users` with nested types gives `users::users`), `large_enum_variant`, and `type_complexity`; everything else passes Clippy with `-D warnings`, including `allow_attributes`, which checks only outer attributes. Mount the file as a module anywhere in a crate; every reference between generated items is relative (`super::super::tables::Trips`), and every reference to this crate is written `::rust_convex::…`.

| Module                      | Contents                                                                                                                |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| `tables`                    | One marker type per table (`tables::Trips`) for `Id<tables::Trips>`, and `tables::Storage` when `_storage` IDs occur.   |
| `tables::<table>`           | `Document`, the table's document type, and the types nested in it.                                                      |
| `types`                     | One declaration per named type (`types::TablesEvents` for `tables/events`).                                             |
| `<module path>`             | One request struct per function (`events::List` for `events:list`; `admin::users::List` for `admin/users:list`).        |
| `<module path>::<function>` | The function's `Output` and the types nested in its arguments (`events::list::Output`, `events::list::PaginationOpts`). |

Every generated struct or enum that has nested types gets a sibling module of the same name in snake_case for them: the nested types of `events::list::Output` are in `events::list::output`. A table, named type, or function result that does not need its own declaration is a type alias (`pub type Output = bool;`).

Each request struct has public fields, one per argument, so it is constructed with a struct literal: a missing argument is a compile error. A function without arguments is a unit struct, used as `&auth::IsAuthenticated`. Each request implements `rust_convex::Request` with the exact function path and its `Output`, and exactly one of `QueryRequest`, `MutationRequest`, or `ActionRequest`.

### Types

| Contract shape                      | Rust                                                                                  |
| ----------------------------------- | ------------------------------------------------------------------------------------- |
| `string`, `boolean`                 | `String`, `bool`                                                                      |
| `float64`                           | `f64`, including NaN, infinities, and negative zero                                   |
| `int64`                             | `i64`; with `semantic: "commitTimestamp"`, a resolved commit timestamp in nanoseconds |
| `bytes`                             | `Vec<u8>`                                                                             |
| `null` on its own                   | `()`, which accepts only `null`, including a backend `void` result                    |
| `dynamic`                           | `rust_convex::Value`, any Convex value, explicitly unchecked                          |
| `id` of table `t`                   | `rust_convex::Id<tables::T>`; an ID of another table is a different type              |
| `array`                             | `Vec<T>`                                                                              |
| `tuple` of 1 to 12 elements         | `(A, B, …)`, encoded as an array of exactly that length                               |
| `record`                            | `BTreeMap<K, V>`, where `K` is `String`, an `Id`, or a generated literal enum         |
| `object`                            | a generated struct with one public field per wire field                               |
| `literal` or a union of literals    | a generated enum with one fieldless variant per literal                               |
| a union including `null`            | `Option<T>` of the remaining variants                                                 |
| a union of distinguishable variants | a generated enum with one variant per member                                          |
| `ref`                               | the named type in `types`                                                             |

### Presence

Optionality and nullability are independent in the contract, and stay independent in Rust:

| Field                  | Rust type          | Encoding                                    | Decoding                                      |
| ---------------------- | ------------------ | ------------------------------------------- | --------------------------------------------- |
| required, not nullable | `T`                | always present                              | missing key is an error                       |
| required, nullable     | `Option<T>`        | `None` sends `null`                         | missing key is an error; `null` is `None`     |
| optional, not nullable | `Option<T>`        | `None` omits the key                        | missing key is `None`; `null` is an error     |
| optional, nullable     | `Field<Option<T>>` | `Omitted` omits; `Value(None)` sends `null` | missing is `Omitted`; `null` is `Value(None)` |

Keys a decoded object has beyond its declared fields are ignored, so a backend that adds a field does not break an older client. Explicitly `dynamic` fields are nullable for this purpose, so an optional dynamic field is a `Field<Value>`.

### Unions

A union is flattened (nested unions merge into it) and deduplicated, and its `null` variant becomes `Option`. The remaining variants must be told apart from the value alone, without trying them in order:

- Variants of different wire kinds (string, boolean, Float64, Int64, bytes, array, object) are distinguished by kind. An ID is a string; a tuple is an array; a record is an object.
- Several variants of one scalar kind must all be literals with distinct values.
- Several object variants must share a required field whose type in each variant is a literal, or a union of literals, with no value in common. The first such field in name order is the discriminant; an object whose discriminant matches no variant is rejected.
- Several array or bytes variants, a `dynamic` variant beside any other, and a nullable named type beside any other are overlapping unions and fail generation. Add a literal discriminant in the backend to separate them.

Variant names come from the literal (`"noSession"` → `NoSession`, `true` → `True`, `1.5` → `Number1_5`, Int64 `-2` → `IntegerMinus2`), the object's single string discriminant value, the referenced named type, or otherwise the wire kind (`String`, `Float64`, `Array`, `Object`, …). An object variant keeps its discriminant field, typed as a single-literal enum that implements `Default`.

### Names

Rust names follow Rust conventions and keep exact backend names on the wire:

- Backend names split into words at non-alphanumeric characters, at lower-to-upper transitions, and at the end of an uppercase run (`HTTPServer` is `HTTP` and `Server`). An all-uppercase name counts as ordinary words. Only ASCII letters and digits survive.
- Types, enum variants, and request structs are UpperCamelCase with acronyms as words (`placePhotos` → `PlacePhotos`, `HTTPServer` → `HttpServer`); fields and modules are snake_case (`calendarExternalId` → `calendar_external_id`, `_creationTime` → `creation_time`).
- A name that would start with a digit gets a leading `_`, and a type capitalizes its first letter (`2fa` is the field `_2fa` and the type `_2Fa`). A field or module that is a Rust keyword is written as a raw identifier (`r#type`). A name with no ASCII letter or digit, or one that cannot be a raw identifier (`self`, `super`, `crate`, `Self`), needs a `[names]` override.
- Nested types take the field's name (`place` → `Place`), with `Element` for an array's element (`Element0`, `Element1`, … for a tuple's), `Key` and `Value` for a record's key and value, and the variant's name for a union member. When a function's `Output`, a table's `Document`, or a named type is nullable and its non-null part needs its own declaration, that declaration takes a `Value` suffix (`Output` is `Option<OutputValue>`); a nullable field keeps the field's name (`Option<Place>`).
- `tables` and `types` are reserved at the root, `Output` inside a function's module, and `Option`, `String`, `Vec`, and `Result` everywhere, because generated code uses them from the prelude.

Two declarations whose Rust names collide in one module, including a backend module path colliding with a function's type module (`events/list` beside `events:list`), are reported with both contract paths. Resolve the collision with a `[names]` override; the generator never adds numeric suffixes.

### Unsupported shapes

Besides everything the format rejects, generation fails with a diagnostic, naming the contract path and backend source, for:

- overlapping unions, as described above;
- record keys mixing IDs of more than one table, or IDs with literals;
- tuples with no elements or more than 12;
- names that cannot become Rust identifiers without an override.

The generator never substitutes `Value` for a shape it cannot represent: `Value` appears only where the contract says `dynamic`.

## Drift checking

Run the check beside the exporter's in the gate, so a backend change that alters the contract fails until both files are regenerated and committed:

```sh
npx convex-contract-export --project convex/tsconfig.json --output contracts/convex-contract.json --check
convex-rust-codegen --config cli/convex-rust.toml --check
```

A failing check prints `<output>: error: The generated Rust is out of date with the Convex contract; run convex-rust-codegen to update it.` The generated module depends only on the contract and the configuration, so the same inputs produce the same bytes on every machine.
