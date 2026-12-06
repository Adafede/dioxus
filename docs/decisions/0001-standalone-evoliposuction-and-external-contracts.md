# ADR-0001: Standalone `smarts-evoliposuction` Isolation and External Contracts

## Context

`apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction` is an offline native CLI for downloading LIPID MAPS Structure Database (LMSD) archives and evolving SMARTS rules. It depends on `reqwest`, `tokio`, `zip`, `rayon`, `smarts-evolution`, and `smarts-rs`, whereas the six shipped applications target `wasm32-unknown-unknown`.

Additionally, upstream `earth-metabolome-initiative/smiles-parser` was renamed to `smiles-rs`, while `smarts-evolution` and `smarts-rs` on `main` depend on different `smiles-rs` releases (`0.1.5` vs `0.2.1`).

## Decision

1. Keep `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction` excluded from the root Cargo workspace (`[workspace].exclude` in `Cargo.toml`) with its own `[workspace]` table and committed `Cargo.lock`, built and tested with `--locked`.
2. Retain the historical `[patch."https://github.com/earth-metabolome-initiative/smiles-parser"]` entry in `.cargo/config.toml` only for resolving prior branch-history git specs during `./mk refquiem`.
3. Treat external wire, file, and endpoint contracts as fixed interfaces:
   - MGF headers and block delimiters (`BEGIN IONS`, `END IONS`, `PEPMASS`, `PRECURSOR_MZ`, `COMMENT=LIPID_MAPS_*`).
   - CX-SMILES extension syntax (`|m:...|`, `|Sg:n:...|`).
   - LIPID MAPS LMSD SDF/TSV fields and ZIP download URL.
   - SPARQL endpoints (QLever and WDQS) and Simple Analytics no-JS pixel configuration.

## Consequences

- Transitive native/CLI dependencies (`sha2`, `digest`, `hashbrown`, `bzip2`) do not enter the WASM bundle dependency graph.
- CI verifies the standalone CLI via `./mk local:test-evoliposuction` using `--locked`.
- Regenerating `smarts-evoliposuction/Cargo.lock` requires upstream `smarts-evolution` and `smarts-rs` to converge on one `smiles-rs` release.

## Alternatives Rejected

- **Adding `smarts-evoliposuction` to workspace members**: Rejected because doing so pulls duplicate majors and `bzip2` into the shared workspace graph.
- **Removing the `.cargo/config.toml` patch**: Rejected while `./mk refquiem` evaluates branch-history commits referencing `smiles-parser`.
