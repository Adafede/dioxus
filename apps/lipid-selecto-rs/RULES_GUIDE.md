# Lipid Classification Rules - User Guide

This document describes how `lipid-selecto-rs` classifies structures via
`crates/lipid-core` (see [ADR-0006](../../docs/decisions/0006-lipid-lookup-first-and-curated-rules.md)
and [`docs/benchmarks/lipid.md`](../../docs/benchmarks/lipid.md) for accuracy
figures):

1. **LMSD lookup first (`crates/lipid-core/src/lookup.rs`)**:
   Each parsed structure is looked up in the bundled LMSD index
   (`public/lmsd_index.bin`) by exact isomeric structure key, connectivity key
   (stereo and charge stripped), or input `INCHIKEY=`. Hits report their `LM_ID`
   and match kind directly.
2. **Curated ordered main-class rules (`crates/lipid-core/src/chemical_class/curated.rules`)**:
   When a structure is not found in LMSD (or the index fails to load),
   classification falls back to an ordered, hand-curated list of LIPID MAPS
   main-class rules. Each rule combines required `all` SMARTS, excluded `none`
   SMARTS, and optional carbon-count bounds; the first matching rule wins.
   Specific classes appear before general ones (for example
   glycerophospholipids before glycerolipids and hopanoids before sterols).
3. **Formula-only fallback (`crates/lipid-core/src/lipids/classify.rs`)**:
   When neither SMILES nor an `INCHIKEY=` hit is available, a conservative
   molecular-formula fallback assigns a broad `XX00` family guess without
   counting it as a structure-confirmed lipid.
4. **MS/MS head-group check (`crates/lipid-core/src/msms.rs`)**:
   For spectra with an assigned class, adduct, precursor *m/z*, and fragment
   peaks, diagnostic head-group fragments are checked and reported in the
   summary and structure cards.
5. **Legacy evolved SMARTS (`crates/lipid-core/src/chemical_class/lmsd.rs`, `legacy.rs`)**:
   The 86 LMSD main-class definitions (`FA`, `GL`, `GP`, `SP`, `ST`, `PR`, `SL`,
   `PK`) supply the UI class table, colors, and metadata; their older
   genetic-algorithm SMARTS are retained in `lipid_core::legacy` only for
   benchmark comparison and custom class lists. Of those 86 legacy SMARTS, **64
   are enabled** and **22 are disabled** in `DISABLED_CLASS_CODES` because they
   contain degenerate evolved tokens (range quantifiers, isotope wildcards,
   impossible atom counts, exotic chirality classes, or fewer than three atoms).

## Regenerating the Legacy Rules or LMSD Index

- **LMSD index**: built offline from the manifest-pinned LMSD snapshot via
  `cargo run --release -p bench --bin build-lmsd-index` (see
  `data/manifest.toml` and `docs/benchmarks/lipid.md`).
- **Legacy SMARTS**: evolved offline by the excluded standalone CLI
  [`lipidmaps/smarts-evoliposuction`](./lipidmaps/README.md).
- **Curated rules**: edit `crates/lipid-core/src/chemical_class/curated.rules`
  directly and re-run `cargo test -p bench --locked` and the `lipid` benchmark
  to confirm `SCIENCE_FLOOR_LIPID_*` ratchets and per-category confusion tables.
