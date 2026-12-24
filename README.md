# rust-convex

`rust-convex` gives Rust applications and command-line tools a compiler-checked contract with a Convex backend. It reads the same format version 1 `convex-contract.json` that [swift-convex](https://github.com/markmals/swift-convex) consumes, exported from the backend by [convex-contract-exporter](https://github.com/markmals/convex-contract-exporter). [`VISION.md`](VISION.md) describes what the project is for.

The library is being designed in [proposal 0001](proposals/); it has no public API yet.

## Getting started

[mise](https://mise.jdx.dev) installs the toolchain and runs every task; nothing else needs to be installed first.

```sh
mise trust && mise install   # Rust, Workbench, hk, dprint, Knope, Varlock, Beads
mise run setup               # crates, this machine's Beads replica, git hooks
mise run check               # the gate
```

| Task                       | What it does                                                                               |
| -------------------------- | ------------------------------------------------------------------------------------------ |
| `mise run test`            | Unit tests and doctests, the examples in this README included                              |
| `mise run doc`             | The rustdoc docs.rs will publish; warnings are errors                                      |
| `mise run package`         | Build the `.crate` into `target/crate/package/` and verify that it compiles                |
| `mise run consumer`        | Lint and test `consumer/`, a downstream crate, against the packaged crate                  |
| `mise run publish:dry-run` | Rehearse the crates.io upload without credentials                                          |
| `mise run fmt`             | Format in place (rustfmt, dprint); accepts paths                                           |
| `mise run check`           | The single blocking gate: all of the above plus Clippy, formatting, workflows, and records |
| `mise run status`          | Where the work stands: phase, next action, who acts                                        |

`mise tasks` lists all of them. The gate needs no credentials, but `publish:dry-run` reads the crates.io index, so it needs the network.

## Layout

| Path                                               | What it holds                                                                               |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| `src/`                                             | The library, its unit tests, and its doctests                                               |
| `consumer/`                                        | A separate crate that depends on the packaged library and tests its public API from outside |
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
