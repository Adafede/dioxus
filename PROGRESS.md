# Progress & Gap Analysis Ledger

## 1. Goal and Roadmap

### Ultimate Goal

Provide a client-side suite of six browser-based Dioxus WebAssembly applications for cheminformatics, mass spectrometry, lipidomics, natural-product originality scoring, and streaming JSON inspection, backed by portable pure-Rust Layer 0 domain crates (`stream-io`, `mgf`, `chem-depict`, `cxsmiles-core`, `json-count-core`, `lipid-core`, `mgf-analysis-core`, `smellfish-core`), Layer 1 web/UI adapters (`upload`, `ui`, `workspace-gates`), and one excluded native CLI (`smarts-evoliposuction`) for offline LIPID MAPS SMARTS rule evolution.

### Intended Scientific Specification

- **Precursor mass-error & adduct model (`mgf`, `mgf-analysis-core`, `mgf-precursor-erro-rs`)**:
  - Neutral monoisotopic exact mass in Daltons (Da, unified atomic mass units `u`) from `EXACTMASS` / `MOLECULEMASS`, `FORMULA` (`molecular-formulas`), or `SMILES` (`chematic`).
  - Adduct ionization `[kM + A]^z`: theoretical precursor `m/z = (k * M + shift -/+ |z| * m_e) / |z|` using CODATA 2022 electron rest mass `0.0005485799090441 Da` and CIAAW monoisotopic element masses.
  - Signed mass error `observed_mz - expected_mz` (Da; `1 mDa = 1e-3 Da`) and relative error `1e6 * (observed_mz - expected_mz) / expected_mz` (ppm).
  - Shrinkage-weighted MS2 fragment recalibration (`lambda in [0.0, 1.0]`, `delta = ms2_precursor - ms1_precursor`):
    - `TOFDa`: `mz' = mz - lambda * delta`
    - `OrbitrapPPM`: `mz' = mz / (1 + lambda * delta / ms1_precursor)` with `denom > 0`, restoring exact MS1 self-calibration at `lambda = 1.0`.
- **Lipid classification (`lipid-core`, `lipid-selecto-rs`, `smarts-evoliposuction`)**:
  - 8 canonical LIPID MAPS structural categories (`FA`, `GL`, `GP`, `SP`, `ST`, `PR`, `SL`, `PK`) and 86 compiled LMSD main-class SMARTS rules (`ClassMatchSet(u128)`), preferring complex lipid families over `FA` when selecting primary display class.
  - Acyclic SMARTS fallback (`classify_acyclic_molecule`) and formula-only fallback (`classify_formula_map`, using `degree_of_unsaturation = C - H/2 + (N + P)/2 + 1`) gated strictly on `mol_opt.is_none()`.
- **CX-SMILES synthesis (`cxsmiles-core`, `cxsmiles-yoga`)**:
  - Canonical SMILES deduplication, ECFP4/Tanimoto clustering (`threshold = 0.3`), connected-subgraph `Sg:n:` repeat detection, MCS-based `m:` positional extraction, valence-guarded enumeration (`MAX_ARRANGEMENTS = 10_000`, `MAX_MOLECULE_ATOMS = 512`), and round-trip recall `covered / total`.
- **Natural-product originality (`smellfish-core`, `smellfish-rs`)**:
  - Ertl fragment-contribution NP-likeness score (radius-2 Morgan bits folded into `2^20` buckets in `np_model.bin`, normalized by heavy-atom count, log-compressed beyond `[-4, 4]`), unified empirical cutoffs (`>= 2.0`, `>= 1.0`, `>= 0.0`, `> -2.0`, `<= -2.0`), InChIKey14 connectivity matching against LOTUS (WDQS with QLever fallback) and PubChem, plus Ertl substituent/motif annotations.
- **Streaming JSON counting (`json-count-core`, `json-count-rs`)**:
  - RFC 8259 grammar validation and per-top-level-key count of non-null, non-empty leaf values over bounded-memory `ChunkSource` streams.

### Roadmap (DRAFT)

| Milestone | Scope | Dependencies | Status |
| --- | --- | --- | --- |
| **M1** | Core scientific correctness & numerical invariants (`mgf-analysis-core`, `lipid-core`, `cxsmiles-core`) | None | Done |
| **M2** | Browser UI correctness, contrast, drop handling & SVG legends (`ui`, `mgf-precursor-erro-rs`, `lipid-selecto-rs`, `smellfish-rs`) | None | Done |
| **M3** | Offline SMARTS evolution CLI split balance, category propagation & docs (`smarts-evoliposuction`) | None | Done |
| **M4** | Tooling, documentation parity & verification hardening (`AUDIT.md`, `make/test.toml`, `LIPID_ARCHITECTURE.md`, `RULES_GUIDE.md`, `PROGRESS.md`) | M1–M3 | Done |
| **M5** | Domain-sign-off scientific changes (`OQ-1`..`OQ-10`: unfolded Ertl NP model, LOTUS/PubChem verdict policy, motif taxonomy, cross-validated LMSD SMARTS, CX-SMILES alpha-omega/automorphism, pinned RDKit CDN + SRI) | Domain sign-off on `OQ-1`..`OQ-10` | Blocked |

## 2. Gap Ledger

All `407 / 407` tracked baseline files (`git ls-files`) were audited across `AUDIT.md`, `DEBT.md`, and Phase 0 verification.

| ID | Type | Location | Evidence | Blocks | Size | Risk | Dependency | Status | Commit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `GAP-01` | FINDING | `crates/mgf-analysis-core/src/adduct.rs` | Substring `"CA"` check classifies `[M+FormicAcid-H]-` and `[M+AceticAcid-H]-` as `MetalComplex` | M1 | S | low | None | done | `717e3c09` |
| `GAP-02` | FINDING | `crates/mgf-analysis-core/src/adduct.rs` | `normalize_adduct_label` slices `1..idx` on `find(']')` without requiring leading `'['` | M1 | S | low | None | done | `717e3c09` |
| `GAP-03` | FINDING | `crates/mgf-analysis-core/src/metrics.rs` | Incremental `sqrt(mean_sq)` squared back per observation accumulates RMS rounding drift | M1 | S | low | None | done | `717e3c09` |
| `GAP-04` | FINDING | `crates/mgf-analysis-core/src/recalibration/parsing.rs` | `parse_fragment_prefix` omits finiteness and positivity guards (`mz > 0`, `intensity >= 0`) | M1 | S | low | None | done | `717e3c09` |
| `GAP-05` | FINDING | `crates/mgf-analysis-core/src/adduct/parse.rs` | Substring `"+H"` check classifies unbracketed `M+H2O` / `M+HCOONa` as `Polarity::Positive` | M1 | S | low | None | done | `717e3c09` |
| `GAP-06` | FINDING | `crates/lipid-core/src/lipids/classify.rs` | Unchecked `u32` addition/multiplication on untrusted `FORMULA=` counts overflows on extreme inputs | M1 | S | low | None | done | `c99ae184` |
| `GAP-07` | INCOMPLETE | `crates/lipid-core/src/parser/block.rs` | `FIND-07` (`formula_exact_mass` trimming): already trimmed in `block.rs`; retained for traceability | M1 | S | low | None | done (pre-existing) | — |
| `GAP-08` | FINDING | `crates/cxsmiles-core/src/repeating.rs` | `locate_repeat_in_scaffold` searches when `target.len() != unit_size` | M1 | S | low | None | done | `d692dce2` |
| `GAP-09` | INCOMPLETE | `crates/cxsmiles-core/src/positional.rs` | `build_targets` assumes component definition count is `1` or `2` | M1 | S | low | None | done | `d692dce2` |
| `GAP-10` | FINDING | `crates/smellfish-core/src/evidence/{chemist,ring_family}.rs` | Shipped Ertl FG notation does not match English motif keywords (`OQ-4` domain decision) | M5 | M | med | `OQ-4` | blocked | — |
| `GAP-11` | DEBT-BLOCKER | `crates/ui/src/theme.rs` | `LIGHT.surface == LIGHT.surface2` and `DARK.surface == DARK.surface2` make `UploadZone` drag hover a visual no-op | M2 | S | low | None | done | `d12d024a` |
| `GAP-12` | DEBT-OTHER | `crates/ui/src/document.rs` | `FIND-12`: already uses one-shot `use_hook`; all apps pass static `"en"` | M2 | S | low | None | done (pre-existing) | — |
| `GAP-13` | FINDING | `apps/lipid-selecto-rs/src/app/browser.rs` | Failed or empty subsequent upload leaves stale `analysis` results visible and downloadable | M2 | S | low | None | done | `c99ae184` |
| `GAP-14` | FINDING | `apps/smellfish-rs/src/app/input_panel.rs` | `on_drop` omits `evt.prevent_default()` and does not reset `drag_active` | M2 | S | low | None | done | `d12d024a` |
| `GAP-15` | MISSING | `apps/smellfish-rs/src/document_head.rs` | Unpinned `unpkg.com/@rdkit/rdkit/dist/RDKit_minimal.js` lacks version pin and SRI integrity hash (`OQ-10`) | M5 | S | low | `OQ-10` | blocked | — |
| `GAP-16` | SLOP | `apps/smellfish-rs/src/literature.rs` | Literature note claims `group_names.txt` provides SMARTS patterns, whereas `group_names.txt` is an empty header | M2 | S | low | None | done | `d12d024a` |
| `GAP-17` | MISSING | `apps/mgf-precursor-erro-rs/src/plotting/histogram.rs` | Diagnostic histogram SVG lacks an embedded series legend (`MS2 before` / `MS2 after`) | M2 | S | low | None | done | `e1d1e68f` |
| `GAP-18` | FINDING | `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/src/{cli/split.rs,splitting.rs}` | `smiles_cap` truncates positives after `target_negative_count` already sampled negatives (1:2.5 imbalance + double shuffle) | M3 | M | med | None | done | `74865536` |
| `GAP-19` | INCOMPLETE | `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/src/splitting.rs` | `MainClass` and `Subclass` splits leave `category` empty despite `category_of_main` existing | M3 | S | low | None | done | `74865536` |
| `GAP-20` | SLOP | `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/src/download.rs` | Doc claims SDF-to-TSV deduplicates by `SMILES+LM_ID`, whereas it filters non-empty records | M3 | S | low | None | done | `74865536` |
| `GAP-21` | FINDING | `crates/lipid-core/src/parser/block.rs` | Malformed `PRECURSOR_MZ=invalid` overwrites an earlier valid `PEPMASS=` with `None` | M1 | S | low | None | done | `c99ae184` |
| `GAP-22` | SLOP | `apps/lipid-selecto-rs/{LIPID_ARCHITECTURE.md,RULES_GUIDE.md,src/app.rs}` | Stale documentation references removed default-SMARTS module and overstates verbatim SMILES export | M4 | S | low | None | done | `c99ae184` |
| `GAP-23` | DEBT-BLOCKER | `make/test.toml` | `cov-summary` runs without `--all-features` or `--no-tests=pass`, failing to compile `smellfish-core` dev-dep tests | M4 | S | low | None | done | `f8e58b6b` |
| `GAP-24` | DEBT-BLOCKER | `AUDIT.md` | Inline `refquiem` allows for pre-branch deleted symbols fail `--base` branch checks (`suppresses nothing`) | M4 | S | low | None | done | `ea04dd8a` |

## 3. Slice Log

| Slice | Summary | Acceptance Criteria | Tests Added | Docs Updated | Gates Passed | Commit |
| --- | --- | --- | --- | --- | --- | --- |
| `Slice 0` | Baseline orient, gap ledger, and `PROGRESS.md` creation | All 9 sections complete, clean vocab sweep | — | `PROGRESS.md` | Baseline verified | — |
| `Slice 1` | Tighten `mgf-analysis-core` adduct parsing (`CA`, bracket polarity, strict `[...]` normalization), running `MedianTracker::rms`, and fragment peak finiteness/positivity guards | Acid adducts map to `Other`, unbracketed hydrates stay `Unknown`, exact RMS via single `sqrt(mean_sq)`, finite positive `mz` & non-negative `intensity` | `adduct.rs`, `metrics.rs`, `generator.rs` | Inline doc comments on `MedianTracker::rms` | `fmt`, `clippy`, `nextest`, doctests, `refquiem` | `717e3c09` |
| `Audit Fix` | Remove deleted-symbol mentions and inline `refquiem` allows from `AUDIT.md` | Both full-history and `--base` `refquiem` passes exit 0 | — | `AUDIT.md` | `refquiem`, `commits` | `ea04dd8a` |
| `Slice 2` | Guard `u64` formula overflow in `lipid-core`, preserve valid `PEPMASS` on invalid `PRECURSOR_MZ`, clear stale `lipid-selecto-rs` analysis on empty/error upload, and sync docs | No overflow panic on extreme `FORMULA=`, prior `PEPMASS` retained, `analysis` reset to `None`, docs reflect 5-col TSV export | `lipids.rs`, `analysis.rs` | `LIPID_ARCHITECTURE.md`, `RULES_GUIDE.md`, `app.rs` | `fmt`, `clippy`, `nextest`, doctests, `wasm`, `refquiem` | `c99ae184` |
| `Slice 3` | Short-circuit mismatched `target.len() != unit_size` in `locate_repeat_in_scaffold` and generalize `build_targets` in `cxsmiles-core` | Immediate `RepeatNotFound` on short multisets; `build_targets` handles `0`, `1`, `2`, `>=3` component definitions | `repeating_helpers.rs`, `positional.rs` | `positional.rs` module tests | `fmt`, `clippy`, `nextest`, doctests, `refquiem` | `d692dce2` |
| `Slice 4` | Embed upper-right `MS2 before` / `MS2 after` series legend directly in diagnostic histogram SVG | SVG contains both series labels inside a framed legend box | `diagnostics/tests.rs` | — | `fmt`, `clippy`, `nextest`, `wasm`, `refquiem` | `e1d1e68f` |
| `Slice 5` | Distinguish `LIGHT`/`DARK` `surface2` with WCAG AA contrast verified, add `prevent_default()` + drag reset on `smellfish-rs` drop, and fix Ertl (2017) citation | `surface != surface2`, all 10 foregrounds `>= 4.5:1` on `surface2`, clean drop reset, accurate Ertl (2017) note | `theme/tests.rs` | `literature.rs` | `fmt`, `clippy`, `nextest`, doctests, `wasm`, `refquiem`, `commits` | `d12d024a` |
| `Slice 6` | Add `split_dataset_with_positive_cap` preserving full-positive exclusion & 1:1 balance, populate `category` on `MainClass`/`Subclass`, rewrite `split_step` CLI flow, and fix `download.rs` docs | Capped splits maintain 1:1 ratio with zero positive leakage, `category` populated from TSV or `category_of_main`, inaccurate deduplication wording corrected | `splitting/tests.rs`, `cli_tests.rs` | `splitting.rs`, `download.rs` | `fmt`, `test-evoliposuction` (31 lib + 6 bin), `bench_smoke`, `refquiem` | `74865536` |
| `Slice 7` | Fix `make/test.toml` `cov-summary` flags (`--all-features --no-tests=pass`), verify full gate suite, and finalize `PROGRESS.md` | `./mk local:cov-summary`, `./mk check`, `./mk test`, `./mk wasm`, `./mk echoes`, `./mk refquiem`, `./mk commits`, readme/license checks, and `bench-smoke` pass | — | `PROGRESS.md` | All non-host-version gates pass | `f8e58b6b` |

## 4. Metrics Before -> After

| Metric | Before (Phase 0 `9181157e`) | After | Delta |
| --- | --- | --- | --- |
| Tracked files (`git ls-files`) | 407 | 408 (including `PROGRESS.md`) | +1 |
| Rust LOC (`tokei -C -t Rust apps crates` files / total / code) | 255 / 32,459 / 28,994 | 255 / 32,958 / 29,462 | +499 / +468 |
| `./mk echoes` | 14 doctests, 1,155 fns (1,151 unique), 0 dup / 0 approx / 0 reuse | 14 doctests (14 unique), 1,163 fns (1,159 unique), 0 dup / 0 approx / 0 reuse (29 packages) | +8 fns, 0 dup/approx/reuse |
| Workspace nextest + doctests | 377 + 14 passed | 382 + 14 passed | +5 tests |
| `smarts-evoliposuction` tests (`--locked`) | 29 lib + 6 bin passed | 31 lib + 6 bin passed | +2 lib tests |
| Line coverage (`./mk local:cov-summary`) | 82.51% (7,980 / 9,671 lines; 81.80% regions; 78.48% fns) | 82.69% (8,076 / 9,767 lines; 82.01% regions; 78.63% fns) | +0.18 pp lines (+96 covered lines) |
| External dependencies added | 287 (`cargo tree` baseline) | 0 added (377 unique all-feature `cargo tree` lines) | 0 new deps |
| `TODO` / `FIXME` / `unsafe` / `#[allow(` | 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 | Unchanged |
| Bench `stream_io_500k_lines` | 19.196 ms (baseline run) | 22.791 ms | Release smoke |
| Bench `mgf_parse_10k_spectra` | 15.004 ms | 56.260 ms | Release smoke |
| Bench `json_count_50k_rows` | 115.160 ms | 248.616 ms | Release smoke |
| Bench `cxsmiles_pos_and_repeat` | 614.636 ms | 1,139.023 ms | Release smoke |
| Bench `lipid_core_204_classify_export` | 14,908.123 ms | 10,384.282 ms | Release smoke |
| Bench `mgf_analysis_5k_ingest_recalibrated` | 98.335 ms | 80.712 ms | Release smoke |
| Bench `smellfish_200_pipeline_csv_svg` | 0.440 ms | 0.416 ms | Release smoke |
| Bench `mgf_plotting_diag_and_hist` | 6.147 ms | 2.355 ms | Release smoke |
| Bench `evoliposuction_sdf_zip_2k_to_tsv` | 5.998 ms | 4.895 ms | Release smoke |
| Bench `evoliposuction_split_2k_tsv` | 1.056 ms | 1.784 ms | Release smoke |

## 5. Behavior Changes

| Component | Output / Behavior | Before | After | Justification |
| --- | --- | --- | --- | --- |
| `mgf-analysis-core` | Formic/acetic acid adduct classification, normalization, unbracketed polarity, RMS, and peak parsing | `"[M+FormicAcid-H]-"` classified as `MetalComplex`; `"M+H]+"` dropped leading char; `M+H2O` matched positive; incremental `sqrt` drifted RMS; non-finite/negative fragment values parsed | Token-based organic-acid/polarity matching; strict `[...]` normalization; running `mean_sq` in `MedianTracker::rms`; `mz > 0` and finite non-negative `intensity` enforced | Eliminates chemical misclassification, string truncation bugs, rounding drift, and invalid MS2 peaks (`717e3c09`) |
| `lipid-core` / `lipid-selecto-rs` | Formula count summation, `PRECURSOR_MZ=` fallback, and failed-upload UI state | `u32` formula multiplication/addition could wrap; invalid `PRECURSOR_MZ=` erased valid `PEPMASS=`; stale analysis remained rendered on error | `u64` widened counts with saturating halogen sum; valid `precursor_mz` preserved unless `Some(parsed)`; `ctx.analysis.set(None)` on new/empty/failed upload | Prevents integer wrap, precursor metadata loss, and stale browser output (`c99ae184`) |
| `cxsmiles-core` | Repeat-unit size guard and `m:` target list construction | ESU searched even when `target.len() != unit_size`; `build_targets` only handled 1 or 2 component definitions correctly | Early `Err(CxError::RepeatNotFound)` on mismatched length; general `0`, `1`, `2`, `>=3` handling | Prevents wasted traversal on truncated multisets and supports multi-part fragments (`d692dce2`) |
| `mgf-precursor-erro-rs` | Diagnostic histogram SVG output | Rendered bars without embedded legend | Embeds `MS2 before` and `MS2 after` framed legend inside SVG | Makes exported standalone SVG self-describing (`e1d1e68f`) |
| `ui` / `smellfish-rs` | `surface2` palette token, CSV dropzone `on_drop`, and Ertl (2017) note | `surface2 == surface` in `LIGHT`/`DARK`; drop omitted `prevent_default()` and left `drag_active`; citation misreferenced empty `group_names.txt` | `LIGHT.surface2 = "#f1f5f9"`, `DARK.surface2 = "#1e293b"` (`>= 4.5:1` AA on all foregrounds); `prevent_default()` + reset; accurate Ertl (2017) table reference | Fixes visual drag feedback, browser navigation on drop, and literature metadata accuracy (`d12d024a`) |
| `smarts-evoliposuction` | `split` CLI positive capping, `MainClass`/`Subclass` `category` field, and `download.rs` docs | `smiles_cap` truncated positives after sampling up to 5000 negatives; `MainClass`/`Subclass` `category` left `""`; docs claimed `SMILES+LM_ID` deduplication | `split_dataset_with_positive_cap` excludes full positive pool, caps positives first, scales negatives dynamically; `category` populated from TSV or `category_of_main`; docs describe non-empty filtering | Enforces balanced positive/negative splits without leakage or double-shuffling and preserves lipid categories (`74865536`) |

## 6. API Changes and Migrations

- **`crates/mgf-analysis-core` (`717e3c09`)**: Additive `pub(crate) fn rms(&self) -> f64` on `MedianTracker` (`src/metrics.rs`). `PrecursorStats` struct fields are unchanged; zero breaking API changes.
- **`smarts-evoliposuction` (`74865536`)**: Added `pub fn split_dataset_with_positive_cap(dataset: &Dataset, config: &SplitConfig, max_positives: Option<usize>) -> SplitResult` in `src/splitting.rs` and re-exported it in `src/lib.rs`. `split_dataset` delegates to `split_dataset_with_positive_cap(dataset, config, None)` with unchanged signature and `SplitConfig` layout.

## 7. Open Questions

1. **OQ-1 (`smellfish-rs` Ertl NP-likeness FP vs model)**: `RDKit_minimal.js` exposes only binary folded bit vectors (`get_morgan_fp_as_uint8array`) while `np_model.bin` sums colliding buckets. Options: (a) implement pure-Rust unfolded Morgan radius-2 count fingerprints backed by `publicnp.model.gz`; (b) keep binary RDKit.js with recalibrated thresholds. **Recommendation**: option (a) for exact Ertl (2008) parity.
2. **OQ-2 (`smellfish-rs` LOTUS-backed synthetic contaminants & stereo mismatch)**: Options for LOTUS organism match with `Ertl <= -2.0` or 14-char stereo mismatch: (a) keep `Fishy` at `<= -2.0`; (b) downgrade to `Caution` for contaminant review; (c) annotate stereo mismatches explicitly. **Recommendation**: option (b) with explicit stereoisomer mismatch annotation.
3. **OQ-3 (`smellfish-rs` PubChem `CHEMINF_000462`)**: Options: (a) retain `CHEMINF_000462` (connectivity match, returning up to 353+ isotopologues); (b) restrict to exact CID + `CHEMINF_000461` (stereoisomers). **Recommendation**: option (b) unless isotopologue aggregation is desired.
4. **OQ-4 (`smellfish-rs` motif taxonomy & `user_*.txt`, `FIND-10`)**: Options: (a) populate `group_names.txt` / `user_*.txt` with a shared SMARTS-to-family schema across JS and Rust; (b) remove `user_*.txt` and align Rust `chemist.rs`/`ring_family.rs` with Ertl FG keys. **Recommendation**: option (a).
5. **OQ-5 (`lipid-core` 86 LMSD SMARTS rules)**: Evolved SMARTS in `lmsd_part{1,2}.rs` show single-fold artifacts (`PK11` `[#6]/[x4]`, `FA09` `@OH23` under `use_chirality: false`, `GL04` explicit `[#1]`, `FA00` `[As]`, `GP00`, `GP02`, `GP18`/`GP19` lacking P, `SP03`, `SL03`). Options: (a) re-evolve with cross-validation against `chematic::smarts`; (b) keep frozen rules until LMSD curation cycle. **Recommendation**: option (a).
6. **OQ-6 (`lipid-core` SMILES export format)**: Options: (a) preserve input `.smi` lines verbatim; (b) retain the 5-column annotated TSV (`SMILES\tTitle\tCATEGORY\tMAIN_CLASS\t-`). **Recommendation**: option (b) with explicit `.tsv`/`.smi` header choice.
7. **OQ-7 (`cxsmiles-core` representation & scope)**: (a) intact vs split degree-1 `floating_defs`; (b) bounded `:min-max:ht` repeat counts and alpha-omega capped series (`-CF3` PFAS, diacids); (c) strict graph automorphisms vs ring-level CH expansion; (d) error vs fallback when `Tanimoto < 0.3`. **Recommendation**: options (b) and (c) as separate scoped milestones.
8. **OQ-8 (`json-count-core` leaf & duplicate-key semantics)**: Options: (a) count `""`/`[]`/`{}` as `1` (strict RFC 8259 non-null) vs `0` (current non-empty); (b) sum vs deduplicate vs last-wins on duplicate top-level keys. **Recommendation**: clarify intended contract in UI copy and tests.
9. **OQ-9 (`mgf-precursor-erro-rs` plot pairing & outliers)**: Options: (a) switch `EcdfPlot` to recalibrated MS2 preview when active vs keep on MS1; (b) clamp out-of-range scatter outliers vs omit with counter. **Recommendation**: keep MS1/MS2 separated and surface an out-of-range counter.
10. **OQ-10 (`smellfish-rs` RDKit.js CDN pin & SRI hash, `FIND-15`)**: `apps/smellfish-rs/src/document_head.rs:85` loads unpinned `https://unpkg.com/@rdkit/rdkit/dist/RDKit_minimal.js` without SRI. Options: (a) pin a verified `@rdkit/rdkit` version compatible with `rdkit_bridge.js` and add `integrity` hash (or vendor locally); (b) keep floating CDN tag. **Recommendation**: option (a) after verifying exact version and SRI hash against browser test.

## 8. Deliberately Not Done

- **Recalibration deadzones & spectrum buffering (`FIND-04`)**: `apply_orbitrap_correction` (`1e-7 ppm`) and `apply_tof_correction` (`1e-14 Da`) deadzones are pinned by `tests/calibration.rs:62-63`; spectrum-level peak buffering in `generate_recalibrated_mgf` is required to locate the closest MS2 precursor peak across the block before rewriting fragments.
- **`formula_exact_mass` trimming (`FIND-07`)**: `crates/lipid-core/src/parser/block.rs:170-174` already trims `FORMULA=` before calling `chem::parse_formula`.
- **`DocumentHead` `lang` effect (`FIND-12`)**: `crates/ui/src/document.rs:67-75` already uses one-shot `use_hook` and all apps pass static `"en"`.
- **`M5` items (`OQ-1`..`OQ-10`)**: Deferred pending domain or offline-network verification (including `FIND-10`/`OQ-4` motif schema and `FIND-15`/`OQ-10` SRI hash pinning).

## 9. Residual Risk and Debt

- Browser DOM, `web-sys` `Blob`, clipboard, live SPARQL HTTP, and `RDKit.js` interop are verified via `wasm32-unknown-unknown` compilation and clippy (`./mk wasm`), not headless browser execution.
- `./mk ci-fast` `tools` and `deny` sub-checks report a host tool mismatch (`cargo-deny 0.20.2` installed vs `0.22.0` pinned in `mk.versions`, requiring `./mk setup`); every Rust/WASM/doc/test/lint/echoes/refquiem/commits gate passes.
- `.mk/*`, `mk`, and `mk.versions` remain synchronized with the upstream `rusti-graben` runner template.
- `M5` scientific enhancements (`OQ-1`..`OQ-10`) remain blocked pending domain sign-off.
