# rust-convex

`rust-convex` gives Rust applications and command-line tools a compiler-checked contract with a Convex backend. `convex-rust-codegen` turns the backend's `convex-contract.json`, the format version 1 contract that [convex-contract-exporter](https://github.com/markmals/convex-contract-exporter) writes and [swift-convex](https://github.com/markmals/swift-convex) also reads, into a Rust module with one request type per public function. A small, stateless HTTP client calls them:

```rust,ignore
use std::time::Duration;

use rust_convex::Client;

use crate::convex_api::events;

let client = Client::new("https://happy-otter-123.convex.cloud")?
    .with_auth_token(access_token)
    .with_timeout(Duration::from_secs(30));

let visits = client.query(&events::Search { trip_id, text: "museum".to_owned() }).await?;
for event in visits {
    client
        .mutation(&events::SetStatus { event_id: event.id, status: events::set_status::Status::Completed })
        .await?;
}
```

`events::SetStatus` fixes the function path, its kind, its arguments, and its result type. Omitting an argument, passing another table's ID, or handing a mutation to `query` does not compile. Each call is one `POST` to the deployment's HTTP API in Convex's lossless value encoding, so Int64, bytes, NaN, and the difference between a missing field and `null` all survive. [`VISION.md`](VISION.md) describes what the project is for.

## Install

The crate is not on crates.io yet. Depend on a release tag, and install the generator from the same tag:

```toml
[dependencies]
rust-convex = { git = "https://github.com/markmals/rust-convex", tag = "v0.1.0" }
```

```sh
cargo install --git https://github.com/markmals/rust-convex --tag v0.1.0 --features codegen --locked rust-convex
```

The client needs a Tokio runtime and uses rustls, so no system OpenSSL is required. The minimum supported Rust version is the `rust-version` in [`Cargo.toml`](Cargo.toml).

## Use

1. Export the contract in the backend repository: `npx convex-contract-export --project convex/tsconfig.json --output contracts/convex-contract.json`.
2. Add `convex-rust.toml` beside your crate's `Cargo.toml`, with `contract = "../contracts/convex-contract.json"` and `output = "src/convex_api.rs"`.
3. Run `convex-rust-codegen --config convex-rust.toml`, commit `src/convex_api.rs`, and mount it with `pub mod convex_api;`.
4. Run `convex-rust-codegen --config convex-rust.toml --check` in your gate beside the exporter's `--check`, so a backend change fails until both files are regenerated.

[Calling Convex from Rust](guides/using-rust-convex.md) walks through authentication, deadlines, errors, and presence. [Generating Rust from a Convex contract](guides/contract-format.md) is the reference for the generator: options, configuration, the generated module's layout, type mapping, naming, and the contract shapes it refuses.

## Getting started

[mise](https://mise.jdx.dev) installs the toolchain and runs every task; nothing else needs to be installed first.

```sh
mise trust && mise install   # Rust, Workbench, hk, dprint, Knope, Varlock, Beads
mise run setup               # crates, this machine's Beads replica, git hooks
mise run check               # the gate
```

| Task                          | What it does                                                                               |
| ----------------------------- | ------------------------------------------------------------------------------------------ |
| `mise run test`               | Unit, integration, and generator tests and doctests, with every feature                    |
| `mise run doc`                | The rustdoc docs.rs will publish; warnings are errors                                      |
| `mise run package`            | Build the `.crate` into `target/crate/package/` and verify that it compiles                |
| `mise run consumer`           | Check `consumer/`'s generated module with the packaged generator, then lint and test it    |
| `mise run publish:dry-run`    | Rehearse the crates.io upload without credentials                                          |
| `mise run fmt`                | Format in place (rustfmt, dprint); accepts paths                                           |
| `mise run check`              | The single blocking gate: all of the above plus Clippy, formatting, workflows, and records |
| `mise run status`             | Where the work stands: phase, next action, who acts                                        |
| `mise run verify:field-guide` | Generate Field Guide's API from its private contract and build it as a downstream crate    |

`mise tasks` lists all of them. The gate needs no credentials, but `publish:dry-run` reads the crates.io index, so it needs the network.

## Layout

| Path                                               | What it holds                                                                               |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| `src/`                                             | The library, its unit tests, and its doctests                                               |
| `src/bin/convex-rust-codegen/`                     | The generator (feature `codegen`): contract reading, lowering, rendering                    |
| `tests/`                                           | Client tests against a fake deployment, codec tests, generator tests, and fixture contracts |
| `scripts/`                                         | The consumer gate and the Field Guide verification behind their `mise` tasks                |
| `consumer/`                                        | A separate crate with a generated module, tested against the packaged library from outside  |
| `Cargo.toml`                                       | Package metadata, the files crates.io receives (`include`), and the lint policy             |
| `mise.toml`, `hk.pkl`                              | Tools, tasks, and git hooks                                                                 |
| `knope.toml`                                       | Versions, changelog, and releases                                                           |
| `.github/workflows/`                               | CI (Linux gate; macOS and Windows tests), release preparation, and publishing               |
| `.agents/skills/`                                  | Instructions for agents writing Rust here                                                   |
| `proposals/`, `decisions/`, `policies/`, `guides/` | The project's records                                                                       |

## Development process

This project follows the Workbench process. [`AGENTS.md`](AGENTS.md) is the operative contract for anyone, human or agent, working here; read it first. Work items live in [Beads](https://github.com/gastownhall/beads): `bd ready` shows what can be worked on now.

## Releasing

Knope owns the version and the changelog. Every pull request adds a change file (`workbench change-files create`) or a `Release-Note: none` trailer. Each push to `main` refreshes one release pull request. Merging it reruns `mise run check` on the merged commit, then publishes the crate to crates.io, tags `v<version>`, and creates the GitHub release; a failed step stops everything after it. The release workflow runs only for the `release` branch of this repository, never a fork's.

The first release is 0.1.0, whatever its change files say: until a release reaches the repository variable `RELEASE_VERSION` (0.1.0 when unset), the Prepare release workflow uses that variable as the next version. Set it to `1.0.0` to declare a stable release.

The workflow publishes with crates.io [trusted publishing](https://crates.io/docs/trusted-publishing), so the repository holds no crates.io token. Publishing makes the source public, so the repository must be public first, with the license [`AGENTS.md`](AGENTS.md) describes; the release workflow refuses to publish from a private repository. crates.io only trusts a workflow for a crate that already exists, so the first version is published by hand:

1. Merge the first release pull request. The release workflow creates the GitHub release and skips crates.io.
2. Create a crates.io API token with the `publish-new` scope and put it in a gitignored `.env.local` as `CARGO_REGISTRY_TOKEN=<token>`. From a clean checkout of the tag (`git switch --detach v<version>`), run `mise run publish`. Then delete `.env.local` and revoke the token.
3. On crates.io, open the crate's **Settings → Trusted Publishing**, choose **Add → GitHub**, and enter the repository owner (`markmals`), the repository name (`rust-convex`), and the workflow filename `release.yml`. Leave the environment empty unless you add one to the `publish` job.
4. In the GitHub repository, set the Actions variable `CRATES_IO_TRUSTED_PUBLISHING` to `true` (**Settings → Secrets and variables → Actions → Variables**). Later releases publish automatically. Once one has, you can restrict the crate to trusted publishing in its crates.io settings, which disables API-token publishing.

## License

MIT. See [LICENSE](LICENSE).
