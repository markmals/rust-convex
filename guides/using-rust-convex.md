---
id: guide.using-rust-convex
title: Calling Convex from Rust
---

# Calling Convex from Rust

This guide takes a Rust crate from a backend's contract to typed calls. The [generation reference](contract-format.md) describes the generated module in detail; the crate's rustdoc is the API reference.

## Add the dependency and the generator

`rust-convex` is distributed from its Git repository. Depend on a release tag, and install the generator from the same tag so the generated code and the library agree:

```toml
[dependencies]
rust-convex = { git = "https://github.com/markmals/rust-convex", tag = "v0.1.0" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

```sh
cargo install --git https://github.com/markmals/rust-convex --tag v0.1.0 --features codegen --locked rust-convex
```

The client is asynchronous and runs on Tokio. It speaks HTTPS through rustls, so it needs no system OpenSSL.

## Generate the module

Export the contract in the backend repository with [convex-contract-exporter](https://github.com/markmals/convex-contract-exporter), then add `convex-rust.toml` to the Rust crate:

```toml
contract = "../contracts/convex-contract.json"
output = "src/convex_api.rs"
```

Run `convex-rust-codegen --config convex-rust.toml`, commit the result, and mount it:

```rust,ignore
// src/lib.rs
pub mod convex_api;
```

Mount it in a library target and make it public. In a binary-only crate, unused generated declarations are dead code; allow that on the module declaration (`#[allow(dead_code)] mod convex_api;`) rather than editing the file. Add `convex-rust-codegen --config convex-rust.toml --check` to the gate beside the exporter's `--check`, so a backend change fails until both files are regenerated.

## Call functions

Create one `Client` per deployment and reuse it; clones share a connection pool. A generated request is a plain value: constructing it performs no I/O, and its type fixes the function path, kind, arguments, and result.

```rust,ignore
use std::time::Duration;

use my_app::convex_api::{events, trips};
use rust_convex::Client;

async fn complete_museum_visits(deployment_url: &str, access_token: String, trip_id: String) -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new(deployment_url)?
        .with_auth_token(access_token)
        .with_timeout(Duration::from_secs(30));

    let Some(trip) = client.query(&trips::Get { trip_id }).await? else {
        return Ok(());
    };
    let visits = client
        .query(&events::Search { trip_id: trip.id.clone(), text: "museum".to_owned() })
        .await?;
    for event in visits {
        client
            .mutation(&events::SetStatus { event_id: event.id, status: events::set_status::Status::Completed })
            .await?;
    }
    Ok(())
}
```

`query` accepts only query requests, `mutation` only mutation requests, and `action` only action requests; each returns the request's `Output`. `event_id` is an `Id<tables::Events>`, so the trip's ID does not fit there. A function whose backend result is `null` or `void` returns `()`.

Each call is one HTTP request to the deployment's `/api/query`, `/api/mutation`, or `/api/action` endpoint, with Convex's lossless value encoding. There is no connection to keep open and no background task: a command-line tool can make one call and exit. A mutation or action whose call fails with a transport error or deadline may still have run on the server; the client never retries.

## Authenticate

`with_auth_token` sends `Authorization: Bearer <token>` on every call from that client; `without_auth_token` stops sending it. The token is whatever your Convex auth configuration accepts, usually a JWT from your identity provider. The client never logs or displays it, including in `Debug` output and errors. When the token is refreshed, make a new client value with the new token: `client.clone().with_auth_token(refreshed)`.

## Set a deadline

`with_timeout` limits each whole call: connecting, sending, the function's execution, and reading the response. Without it a call waits as long as the server takes, which for an action can be minutes. A call that exceeds its deadline fails with a transport error whose `is_timeout()` is true.

## Handle errors

Every failure is a `rust_convex::Error` naming the function path. Match the variants you can act on and keep a wildcard arm, because more may be added:

| Variant           | Meaning                                                                                                                          |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `Application`     | The function threw a `ConvexError`. `data()` is its payload; `decode_data::<T>()` decodes it to your type.                       |
| `Function`        | The function failed without application data: an uncaught exception or rejected arguments.                                       |
| `Http`            | The deployment answered with an HTTP error status, such as 401 for a token it does not accept.                                   |
| `Transport`       | The request did not complete: connection, TLS, deadline, or a broken response stream.                                            |
| `InvalidResponse` | The deployment's answer was not a Convex function response.                                                                      |
| `Encode`          | An argument could not be encoded: a dynamic object key Convex does not accept, such as one beginning with `$`. Nothing was sent. |
| `Decode`          | The result did not match the generated `Output`, usually because the deployment and the contract differ.                         |

```rust,ignore
match client.mutation(&auth::SignInWithUsernamePassword { username, password }).await {
    Ok(outcome) => handle(outcome),
    Err(rust_convex::Error::Application(error)) => {
        let reason: String = error.decode_data()?;
        eprintln!("sign-in refused: {reason}");
    }
    Err(error) => return Err(error.into()),
}
```

A `Decode` error carries the path of the mismatch inside the result, such as `page[3].place.latitude`. It means the deployment no longer matches the contract the module was generated from: export the contract again and regenerate.

## Preserve wire meaning

Generated types keep the distinctions Convex makes:

- An optional field is an `Option<T>`; `None` leaves the key out. A required field that may be `null` is also an `Option<T>`, but `None` sends `null` and the field must always be given.
- An optional field that may also be `null` is a `Field<Option<T>>`, because leaving a key out and sending `null` mean different things to a backend: `Field::Omitted`, `Field::Value(None)`, and `Field::Value(Some(value))`.
- `i64` and `f64` stay distinct: an Int64 travels as an integer envelope, never as a JSON number, and a Float64 keeps NaN, infinities, and negative zero.
- Bytes are `Vec<u8>`, never a base64 string.
- `Id::new_unchecked` turns a stored string back into an ID. It checks nothing: the document may not exist, and the ID may belong to another table. An ID received from the backend is already typed.

`rust_convex::Value` holds any Convex value. Generated code uses it only where the contract is explicitly `dynamic`; `Value::from_json` and `Value::to_json` convert it to and from Convex's encoded JSON.
