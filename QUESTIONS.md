# Unresolved Scientific and Product Questions

Each entry below records a domain or scientific choice that cannot be settled from code or specifications alone. No code path silently hides these choices; each requires explicit input, configuration, or domain curation.

## H-05: Cross-Validation vs Held-Out Evaluation in `smarts-evoliposuction`

- **Question**: Should `smarts-evoliposuction` replace single-fold in-sample evaluation with k-fold cross-validation or a stratified train/validation split when reporting `best_mcc` and `best_coverage_score`?
- **Options**:
  1. Run k-fold stratified cross-validation across `EvolutionTask` folds (`vec![fold_0, ..., fold_k]`).
  2. Hold out a fixed validation fraction (`20%`) and report both training and validation MCC in `smarts_results.csv`.
- **Consequence of each**: Single-fold evaluation rewards overfitted SMARTS (such as `PK11` or `FA10`) with high in-sample MCC that generalize poorly outside the training pool. Since ADR-0006 the evolved SMARTS no longer classify anything at runtime, so this affects the research tool only.
- **Recommendation**: Add `--folds <k>` (defaulting to `5`-fold stratified CV or explicit `--in-sample` opt-in) and report held-out validation MCC alongside training MCC.
- **Affected code paths**: `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/src/evolve.rs`, `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/src/cli/report.rs`.
