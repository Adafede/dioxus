# LipidMaps Data & SMARTS Evolution

This directory holds tooling for downloading the LIPID MAPS Structure Database
(LMSD) and evolving SMARTS classification rules offline for `lipid-selecto-rs`.

## Directory Layout

```text
lipidmaps/
├── README.md                     this file
└── smarts-evoliposuction/        standalone CLI for SMARTS evolution (excluded from workspace)
    ├── Cargo.toml
    ├── Cargo.lock
    ├── README.md
    └── src/
        ├── cli.rs                CLI argument parsing and subcommand dispatch
        ├── cli/                  subcommand handlers and report/ordering helpers
        ├── cli_tests.rs          CLI and manifest integration tests
        ├── download/             SDF-to-TSV stream converter (`sdf.rs`)
        ├── download.rs           fetch LMSD.sdf.zip and convert to TSV
        ├── error.rs              CLI error types
        ├── evolve/               evaluation progress observer (`observer.rs`)
        ├── evolve.rs             run smarts-evolution GA per class
        ├── lib.rs                library exports
        ├── main.rs               CLI binary (download / split / evolve / all)
        ├── manifest.rs           CSV manifest I/O
        ├── results_io.rs         result CSV readers, writers, and resume filter
        ├── splitting/            slug/ranking helpers and split types
        └── splitting.rs          split TSV into per-class +/- SMILES pairs
    └── examples/
        └── bench_smoke.rs        release-mode SDF/split benchmark harness
```

Downloaded `LMSD.sdf.zip` and `LMSD.sdf.tsv` artifacts are gitignored and never
committed to the repository.

## Workflow

### 1. Evolve SMARTS from LIPID MAPS

Use `smarts-evoliposuction` (with `--locked` and `--manifest-path` from the repo
root, or `cargo run --release --locked` inside `smarts-evoliposuction/`):

```bash
cargo run --release --manifest-path apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/Cargo.toml --locked -- \
    all \
    --output-dir ./results \
    --generations 500 \
    --population 100
```

Stages:

1. **Download**: fetches `LMSD.sdf.zip` from
   `https://www.lipidmaps.org/files/?file=LMSD&ext=sdf.zip` and converts the SDF
   records into a 19-column TSV (`LMSD.sdf.tsv`).
2. **Split**: parses the TSV and creates deterministic balanced positive and
   negative SMILES files per LIPID MAPS category, main class, and (when enabled)
   subclass.
3. **Evolve**: runs
   [`smarts-evolution`](https://github.com/earth-metabolome-initiative/smarts-evolution)
   to search for compact SMARTS patterns maximizing Matthews Correlation
   Coefficient (MCC), isolating per-class failures.

`smarts_results.csv` records one row per class with columns:

  | Column | Description |
  | --- | --- |
  | `level` | `category`, `main_class`, or `subclass` |
  | `label` | Human-readable class label |
  | `main_class` | LIPID MAPS main class code (e.g. `FA01`) |
  | `subclass` | Subclass code (e.g. `FA0101`) |
  | `slug` | URL-safe identifier for resume tracking |
  | `positive_count` | Number of positive SMILES used |
  | `negative_count` | Number of negative SMILES used |
  | `best_smarts` | Evolved SMARTS pattern |
  | `best_mcc` | Best MCC score |
  | `best_coverage_score` | Positive-set coverage score |
  | `status` | `ok`, `empty_after_parse`, `read_error`, etc. |

### 2. Curated rules in `lipid-core`

Selected SMARTS rules from LMSD evolution are stored statically in
`crates/lipid-core/src/chemical_class/lmsd_part{1,2}.rs` (exposed publicly via
`lipid_core::lmsd_classes()`). Each `ChemicalClass` carries `index`, `code`
(crate-internal, e.g. `"FA01"`), `name`, `smarts`, `color`, `family`
(`LipidFamily` enum), and a `disabled` flag (`ChemicalClass::is_disabled()`;
degenerate evolved rules listed in `DISABLED_CLASS_CODES` keep their slot but
never match). The legacy SMARTS set is exposed for comparison via
`lipid_core::legacy`, while runtime classification looks up structures in the
LMSD index first and falls back to `curated.rules` (ADR-0006). Default
`lmsd_smarts_set()` compiles only the 64 enabled rules once into a shared
`SmartsSet` plus slot-to-index map.

### 3. UI integration

Inside `apps/lipid-selecto-rs`, `lipid_core::lmsd_classes()` and
`lipid_core::lmsd_classes_by_family()` feed the class selector cards while
`lipid_core::BlockExtractor`, `classify_blocks`, and `build_analysis_from_classified`
drive MGF/SMILES classification, grouping results in canonical LIPID MAPS family
order (`FA`, `GL`, `GP`, `SP`, `ST`, `PR`, `SL`, `PK`).

## Data Sources and External Dependencies

- **LMSD.sdf.zip**: `https://www.lipidmaps.org/files/?file=LMSD&ext=sdf.zip`
- [`smarts-evolution`](https://github.com/earth-metabolome-initiative/smarts-evolution) ---
  GA SMARTS search
- [`smarts-rs`](https://github.com/earth-metabolome-initiative/smarts-rs) ---
  SMARTS matching library
- [`smiles-rs`](https://github.com/earth-metabolome-initiative/smiles-rs) ---
  SMILES parser

See [`smarts-evoliposuction/README.md`](./smarts-evoliposuction/README.md) for
CLI options and `--locked` build requirements.
