# Unresolved Scientific and Product Questions

Each entry below records a domain or scientific choice that cannot be settled from code or specifications alone. No code path silently hides these choices; each requires explicit input, configuration, or domain curation.

## H-01: Ertl NP-Likeness Scoring Calibration and Folded `np_model.bin` Table

- **Question**: Is `smellfish` calibrated against the original occurrence-weighted Ertl et al. (2008) formulation (`CountWeighted`) or RDKit's `Contrib/NP_Score/npscorer.py` distinct-bit formulation (`DistinctBits`), and is `apps/smellfish-rs/public/np_model.bin` to be regenerated with unfolded 32-bit Morgan keys and disconnected counterion stripping?
- **Options**:
  1. Keep `CountWeighted` (weights repeated fragments by multiplicity) and regenerate an unfolded 32-bit `np_model.bin` without modulo-`2^20` collision summing (`~12.2%` of occupied buckets currently collide), stripping counterions before scoring.
  2. Switch to `DistinctBits` (matching RDKit `npscorer.py` `scoreMolWConfidence`) and calibrate verdict thresholds (`+2.0` / `-2.0`) against that distribution.
- **Consequence of each**: On symmetric molecules such as benzene, `CountWeighted` yields `6x` the raw numerator of `DistinctBits`, changing scores relative to the fixed `+2.0` / `-2.0` verdict thresholds. Collision folding alters individual fragment contributions in `~12.2%` of occupied buckets, and leaving counterions attached alters both heavy-atom denominator and fragment sum.
- **Recommendation**: Expose the scoring mode explicitly (`CountWeighted` vs `DistinctBits`, defaulting to documented `CountWeighted` without any silent JS fallback), strip counterions to the largest organic fragment, and regenerate `np_model.bin` with unfolded 32-bit hashes once verified against RDKit `publicnp.model.gz`.
- **Affected code paths**: `crates/smellfish-core/src/np_score.rs`, `apps/smellfish-rs/public/np_model.bin`, `apps/smellfish-rs/src/pipeline.rs`.

## H-02: Kingdom-Enrichment Threshold and Ertl (2017) Functional-Group Extraction

- **Question**: After fixing the `100x` unit bug (`0.05` on `0–100%` data) in `apps/smellfish-rs/public/motif-library.js`, what kingdom-enrichment cutoff (`5.0%`, `1.0%`, or statistical odds ratio) and functional-group matcher (`Ertl 2017` algorithmic extractor vs constrained SMARTS) define a kingdom-enriched natural-product motif?
- **Options**:
  1. Keep the corrected `5.0%` percentage threshold with constrained SMARTS for `O[Cal]`, `O[Car]`, `N[Cal]`, `[R]C(O)=O`, and related Ertl notation, or replace all SMARTS translations with a direct implementation of Ertl's 2017 functional-group algorithm.
  2. Use a `1.0%` cutoff or an explicit enrichment-ratio test across the four kingdoms (`animals`, `plants`, `fungi`, `bacteria`).
- **Consequence of each**: `kingdom_enriched > 0` gates the `"Likely novel NP"` verdict when no database record exists; broad SMARTS or a sub-percent cutoff inflates `"Likely novel NP"` classifications on routine synthetic esters, ethers, and alcohols.
- **Recommendation**: Implement Ertl's 2017 algorithmic functional-group detector in Rust (`smellfish-core`) paired with a `5.0%` cutoff (or configurable threshold) and resolve the 6 source-class conflicts between `ertl_source_vs_synthetic.txt` and `ertl_kingdom_enrichment.txt`.
- **Affected code paths**: `apps/smellfish-rs/public/motif-library.js`, `apps/smellfish-rs/public/ertl_kingdom_enrichment.txt`, `apps/smellfish-rs/public/ertl_source_vs_synthetic.txt`, `crates/smellfish-core/src/evidence/verdict.rs`.

## H-03: Filtering vs Exact Scaffold Matching for `lotus_1percent_scaffolds.txt`

- **Question**: Should ubiquitous fragments (`c1ccccc1`, `CC(C)C`, `OC(C)C`, `O=C(O)C`, `O=COC`, `O=C(OC)C`) be removed from `apps/smellfish-rs/public/lotus_1percent_scaffolds.txt`, or matched strictly as extracted Murcko/MORTAR scaffolds rather than raw SMARTS substructure queries?
- **Options**:
  1. Match `lotus_1percent_scaffolds.txt` strictly against extracted Murcko/MORTAR scaffolds (canonical SMILES equality) instead of `get_qmol` substructure matching.
  2. Curate out acyclic/monocyclic ubiquitous fragments (`<= 6` heavy atoms or benzene/acetate) from `lotus_1percent_scaffolds.txt`.
- **Consequence of each**: Substructure matching `c1ccccc1` or `O=C(O)C` flags virtually any phenyl- or acetate-containing synthetic molecule as having a LOTUS-prevalent scaffold, which promotes `"Citation needed"` verdicts to `"Likely NP"`.
- **Recommendation**: Use canonical equality over extracted Murcko/MORTAR scaffolds rather than raw SMARTS substructure matching.
- **Affected code paths**: `apps/smellfish-rs/public/lotus_1percent_scaffolds.txt`, `apps/smellfish-rs/assets/rdkit_bridge.js`, `crates/smellfish-core/src/evidence/verdict.rs`.

## H-04: Re-Evolving or Curating Degenerate GA-Evolved SMARTS in `lipid-core`

- **Question**: Which curated chemical SMARTS or re-evolved constraints replace the degenerate GA-evolved rules in `crates/lipid-core/src/chemical_class/lmsd_part1.rs` and `lmsd_part2.rs` (`PK11`, `FA00`, `FA10`, `GL01`, `PR02`, `SP01`, `SP03`, `SP04`, `GP00`, and rules containing vacuous tokens such as `[!224*]`, `[D{-11}]`, `[!H{-14}]`)?
- **Options**:
  1. Re-run `smarts-evoliposuction` after disabling degenerate wildcard/isotope/range/octahedral-chirality tokens and evaluating against both cross-family lipid negatives and non-lipid drug/metabolite decoys.
  2. Author curated textbook SMARTS per LMSD main class with explicit cross-family negative validation tests.
- **Consequence of each**: Until replaced, matching rules such as `PK11` (`[#6]/[x4]`) or `FA00` (`*#,-,=[As]`) over-match non-polyketides or non-lipids, even after fixing the `FattyAcyls` priority hijack in `SpectrumBlock`.
- **Recommendation**: Re-evolve with constrained SMARTS grammar and non-lipid decoys, then review and lock per-class positive and cross-family negative test fixtures.
- **Affected code paths**: `crates/lipid-core/src/chemical_class/lmsd_part1.rs`, `crates/lipid-core/src/chemical_class/lmsd_part2.rs`.

## H-05: Cross-Validation vs Held-Out Evaluation in `smarts-evoliposuction`

- **Question**: Should `smarts-evoliposuction` replace single-fold in-sample evaluation with k-fold cross-validation or a stratified train/validation split when reporting `best_mcc` and `best_coverage_score`?
- **Options**:
  1. Run k-fold stratified cross-validation across `EvolutionTask` folds (`vec![fold_0, ..., fold_k]`).
  2. Hold out a fixed validation fraction (`20%`) and report both training and validation MCC in `smarts_results.csv`.
- **Consequence of each**: Single-fold evaluation rewards overfitted SMARTS (such as `PK11` or `FA10`) with high in-sample MCC that generalize poorly outside the training pool.
- **Recommendation**: Add `--folds <k>` (defaulting to `5`-fold stratified CV or explicit `--in-sample` opt-in) and report held-out validation MCC alongside training MCC.
- **Affected code paths**: `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/src/evolve.rs`, `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/src/cli/report.rs`.
