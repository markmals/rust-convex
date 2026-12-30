---
title: A Vision for Rust Convex
updated: 2026-12-23
---

# A Vision for Rust Convex

## Introduction

Rust Convex gives Rust applications and command-line tools a compiler-checked contract with their Convex backend. Developers call backend functions, supply arguments, and consume results through Rust types derived from the backend, without maintaining a parallel set of string paths, argument maps, and handwritten response types. It is the Rust counterpart of [Swift Convex](https://github.com/proj-theseus/swift-convex) and consumes the same runtime-neutral contract that [convex-contract-exporter](https://github.com/proj-theseus/convex-contract-exporter) derives from the backend's TypeScript.

Its first consumer is Field Guide's agent-first command-line interface, which needs fast, one-shot, typed calls from short-lived processes rather than a long-lived synchronizing connection.

[Proposal 0001](proposals/0001-typed-convex-contracts.md) implements the minimum: the lossless value codec, the stateless HTTP client, and `convex-rust-codegen` with drift checking. The implementation is accepted and released: 0.1.0 as a Git tag, then 0.1.1, the first release under the MIT License, on crates.io.

## Goals

- Catch endpoint, argument, result, and document-ID mismatches when a Rust program compiles, not when it calls the backend.
- Preserve the meaning of Convex values across the language boundary, including distinctions that ordinary JSON and `Option` handling erase: absent versus null, Int64 versus Float64, bytes, and non-finite floats.
- Make generated APIs readable at the call site and reviewable in source, using Rust naming, ownership, and error conventions.
- Keep builds reproducible without deployment credentials, Node, or a running backend.

## Minimum viable product

A Rust program can generate types from a real backend's contract, call a query, a mutation, and an action through them over Convex's HTTP API with a bearer token, and see incompatible backend changes fail generation, drift checks, or compilation. The supported contract subset and every unsupported shape are explicit.

## Design principles

- **Fidelity before convenience.** Preserve wire meaning and fail on an unsupported contract rather than silently widening it; a generated type never accepts a value the backend's type would reject, or rejects one it would accept.
- **One source of truth.** Rust declarations follow the backend contract; application developers do not maintain a second endpoint catalogue, and a drift check says when generated code is stale.
- **Rust at the boundary, exact names on the wire.** Choose names and types for clear Rust use while retaining exact backend names for transport.
- **Small runtime, explicit costs.** One-shot calls use Convex's official HTTP endpoints with no connection setup beyond the request; anything heavier is a separate, opt-in direction.
- **Visible limits.** Static types describe a generated snapshot, not authorization, document existence, or an assurance that a deployment matches it.

## Beyond the minimum

- Live query subscriptions over Convex's WebSocket protocol would serve long-running Rust programs, at the cost of a synchronization runtime that one-shot command-line calls do not need.
- Build-script generation into Cargo's output directory would remove checked-in generated source for projects that prefer it.

## Non-goals

- Authoring Convex backend functions in Rust — the source contract belongs to the existing TypeScript backend.
- Reimplementing Convex's database or synchronization protocol — that would create a separate correctness and maintenance burden.
- Claiming equivalence between Rust's nominal types and every TypeScript type — some structural and dynamic contracts have no lossless static Rust representation, and those fail generation instead.

## Revision history

| Date       | Change                                                     | Related proposal                                          |
| ---------- | ---------------------------------------------------------- | --------------------------------------------------------- |
| 2026-12-23 | Recorded the initial project intent.                       | N/A                                                       |
| 2026-12-23 | Implemented the codec, HTTP client, and generator (0.1.0). | [proposal.0001](proposals/0001-typed-convex-contracts.md) |
| 2026-12-23 | Made the repository public under the MIT License.          | N/A                                                       |
| 2026-12-23 | Published 0.1.1 to crates.io.                              | N/A                                                       |
