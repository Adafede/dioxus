# ADR-0002: WASM Panic Semantics and `chem-depict` Input Bounds

## Context

Earlier repository notes conflicted across `Cargo.toml`, `README.md`, `make/web.toml`, `docs/ARCHITECTURE.md`, and `chem-depict`: profile comments claimed `panic = "unwind"` in `[profile.wasm-release]` enabled `std::panic::catch_unwind` recovery in browser WebAssembly builds, whereas `docs/ARCHITECTURE.md` noted that `wasm32-unknown-unknown` compiles `std` with `panic = "abort"`. Meanwhile, `[profile.release]` enables `panic = "abort"` on host targets.

## Decision

1. Pre-parse bounds in `chem-depict` (`16_384`-byte SMILES cap, `512`-atom depiction cap) are the primary crash prevention mechanism across all targets, including `wasm32-unknown-unknown` and host `--release`.
2. `std::panic::catch_unwind` in `chem-depict` acts solely as defense-in-depth on unwinding native builds (such as `dev` and `test` host runs).
3. `[profile.wasm-release]` retains `opt-level = "s"` (measured `1.9x` faster on canonicalization than `"z"` for ~5% size increase) and `strip = "debuginfo"` (stripping DWARF while preserving `__wasm_bindgen_unstable` custom sections on LLVM 23+), without claiming browser `catch_unwind` recovery.

## Consequences

- Documentation in `Cargo.toml`, `README.md`, `make/web.toml`, `docs/ARCHITECTURE.md`, and `chem-depict` agrees on one factual runtime model.
- Any untrusted SMILES or molecule graph entering `chem-depict` or `cxsmiles-core` must be rejected by explicit size/atom checks before calling `chematic`.

## Alternatives Rejected

- **Enabling `-C panic=unwind` with `-Z build-std` on nightly**: Rejected to preserve pinned stable Rust (`1.100.1`) reproducibility.
- **Dropping `strip = "debuginfo"` in `wasm-release`**: Rejected because `strip = "none"` grows shipped bundles by ~53% and `strip = "symbols"` drops `__wasm_bindgen_unstable` on LLVM 23+.
