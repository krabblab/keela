# AGENTS.reference.md

## Provenance And Decisions

- Agentskill Version: `2.1.0`.
- Evidence Schema Version: `4`.
- Repository Revision: `258d931d90c45903a257f65d55574ca1e64f9e8a`.
- Configuration: default signature enabled.
- Maintainer-Confirmed Decisions: Rust for the whole toolchain; programs compile through
  WebAssembly and are packed with a prebuilt Wasmtime runtime; memory uses reference counting;
  target plugins are separate processes over JSON-RPC; Keela has its own brand, apart from
  Krabb's; code style, checks, CI, and Agentskill follow Krabb (2026-12-22).
- Implementation Decisions: each step from source to program is its own crate, so a later step
  cannot leak into an earlier one; the coverage gate reads the workspace instead of a list, so
  no crate can be forgotten; Windows on aarch64 runs tests without coverage, as in Krabb.
- Unresolved Uncertainty: the WebAssembly path is unproven until the prototype has run on all six
  platforms. Roadmap items are plans, not shipped behavior.

## Evidence

Agentskill 2.1.0 scopes and evidence (schema 4), with signature auto and standard budget, found
the root scope and six crates. The crates have no guidance of their own: each is too small to
differ from the root. Direct inspection covered every Rust source, the Cargo manifests, the
Makefile, `keela-scripts`, `lefthook.yml`, `deny.toml`, and `.github/workflows`.

---

> Generated and maintained by [Agentskill](https://github.com/airscripts/agentskill).
> Do not touch this file. It is automatically managed by Agentskill.
