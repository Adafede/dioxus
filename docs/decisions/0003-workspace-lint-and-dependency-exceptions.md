# ADR-0003: Workspace Lint Allows, Dependency Bans, and Mutation Scope

## Context

The workspace enforces `clippy::pedantic = "deny"`, `cargo_deny`, and `cargo-mutants` gates via `./mk` and `crates/workspace-gates`. Previously these exceptions lived in a separate `DEBT.md` ledger.

## Decision

Record structural gate exceptions directly in their enforcing configuration files and keep only the architectural rationale here:

1. **Workspace Clippy allows (`Cargo.toml`, 3 total)**:
   - `multiple_crate_versions = "allow"`: `dioxus` optional subsystems pull two versions of `const-serialize` (`0.7.2` vs `0.8.0-alpha`); duplicate versions remain strictly audited in `deny.toml`.
   - `suboptimal_flops = "allow"`: preserves exact IEEE-754 non-FMA rounding (`min - span * 0.05`) on six cold plot-axis padding expressions.
   - `redundant_pub_crate = "allow"`: mutually exclusive with `rustc`'s `unreachable_pub = "deny"` on crate-internal modules; `unreachable_pub = "deny"` stays enforced.
2. **Duplicate crate skips (`deny.toml`)**: limited strictly to the 15 transitive splits across `dioxus` optional features, `lotus-search`, and `gloo-timers`; `cargo-deny` fails on any unnecessary skip.
3. **Mutation exclusions (`.cargo/mutants.toml`)**: excludes build scripts, `main.rs`, Dioxus UI modules (`app.rs`, `app/**`, `wasm_entry.rs`), SVG plotters (`plotting/**`), static example lists (`examples/**`), and static SMARTS tables (`lmsd_part*.rs`), while covering all executable domain logic in `MUTANTS_PACKAGES` (`mk.local`).

## Consequences

- Deleting `docs/DEBT.md` removes duplicated manual bookkeeping while `crates/workspace-gates` and `./mk ratchet` enforce the `Cargo.toml` allow ceiling (`<= 3`), `COVERAGE_FAIL_UNDER_LINES` floor, and full Layer 0 `MUTANTS_PACKAGES` coverage directly from configuration files.

## Alternatives Rejected

- **Maintaining a manual markdown ledger synced by tests**: Rejected because partial checks drifted from `mk.local` and duplicated rationale already owned by `Cargo.toml` and `deny.toml`.
