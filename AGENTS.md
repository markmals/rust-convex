# Rust Convex

This project follows the Workbench process. Workbench loads from `.workbench`, a gitignored link that `mise install` restores: when `.workbench` is missing or dangling, the harness loads no Workbench content and tasks that call `workbench` fail, so run `mise install`.

This file holds only what is true of this project. The process itself comes from the Workbench package.

## Purpose and layout

`rust-convex` is a Rust library published to crates.io. Its public API, documentation, and packaged files are its product: downstream crates depend on all three.

- `src/lib.rs` and its modules: the library, unit tests beside the code, doctests on public items. The README's Rust examples also run as doctests.
- `consumer/`: a separate Cargo project that depends on the crate as `mise run package` produced it (`target/crate/package/rust-convex-<version>/`, the unpacked `.crate`) and tests the public API from outside. It is never published.
- `Cargo.toml`: metadata crates.io shows, `include` (exactly which files are uploaded), `rust-version`, and the lint policy.
- `knope.toml`, `.changeset/`, `CHANGELOG.md`: versions and release notes. Knope writes the version into `Cargo.toml`, `Cargo.lock`, and `consumer/Cargo.toml` together.
- `.agents/skills/writing-rust/`: how to write and review Rust for this library. Load it before changing `src/` or `consumer/`.

## Commands

- `mise run test`: unit tests and doctests. `mise run doc`: rustdoc with warnings denied.
- `mise run package`: build the `.crate` into `target/crate/package/` and verify that the unpacked copy compiles; `cargo package --list --allow-dirty` shows its files. It uses its own target directory: sharing `target/` with `test` would rebuild the same library unit over the tests' copy.
- `mise run consumer`: package, then lint and test `consumer/` against the packaged crate. `consumer/` does not load in Cargo or rust-analyzer until this has run once for the current version.
- `mise run publish:dry-run`: rehearse the crates.io upload; needs the network, no credentials.
- `mise run publish`: the real upload, run by the release workflow under `varlock run`. Never run it yourself unless the owner asks for the first manual publish described in `README.md`.

## Platform rules and preview

- The public API is a semver contract. Removing or changing a public item, adding a variant to an exhaustive enum, adding a required trait method, or losing an auto trait (`Send`, `Sync`, `Unpin`) is a breaking change: record it with a `major` change file. Additive API is `minor`; fixes are `patch`. While the version is `0.x`, Knope follows Cargo's rules and shifts each type down one place: `major` bumps 0.1.0 to 0.2.0, and `minor` and `patch` bump it to 0.1.1. Raising `rust-version` is a deliberate decision the change file states.
- A change to public behavior updates the consumer tests in `consumer/tests/` in the same commit. Never weaken one to make a change pass; a failing consumer test means downstream code breaks too.
- A file the library reads at build time (`include_str!`, `include_bytes!`, a `build.rs`) must be added to `include` in `Cargo.toml`; `mise run package` fails until it is.
- New dependencies need a reason; prefer `std`. Optional dependencies go behind additive features, and each feature combination must build.
- Preview a change the way a user meets it: `mise run doc` and read `target/doc/rust_convex/index.html`, then `mise run consumer`. `mise run check` is the gate CI runs on Linux; CI also runs `test` and `consumer` on macOS and Windows.
- License only once public. While the repository is private it carries no license: no `LICENSE` file and no license metadata. The change that makes it public copies `.agents/templates/LICENSE` to `LICENSE` with the year in its copyright line, adds `license = "MIT"` to `Cargo.toml` (crates.io requires it; `include` already ships `LICENSE`), and adds a `## License` section to `README.md` reading `MIT. See [LICENSE](LICENSE).` The License job in `.github/workflows/workbench.yml` fails a pull request that gets either side wrong, and the release workflow refuses to publish to crates.io from a private repository. Never use another license, and never publish while the repository is private.
