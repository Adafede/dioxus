# Unresolved Scientific and Product Questions

Each entry below records a domain or scientific choice that cannot be settled from code or specifications alone. No code path silently hides these choices; each requires explicit input, configuration, or domain curation.

## H-06: Series With Several Independent Moving Groups in `cxsmiles-core`

- **Question**: When a series moves two or more substituents independently (for example chloro and fluoro on a biphenyl), what should `cxsmiles-core` emit?
- **Options**:
  1. One construct with one `m:` block per group, as now. Readers enumerate every combination of positions, so 3 inputs can enumerate to 9 structures.
  2. Refuse the series with an error that names the moving groups.
  3. Emit one construct per distinct arrangement of the other groups, so each construct has a single moving group.
- **Consequence of each**: Option 1 over-generates and shows up as lost precision in `docs/benchmarks/markush.md`. Option 2 gives no output for series a chemist may still want summarised. Option 3 keeps enumeration exact but returns several CX-SMILES for one input set, which the UI and the copy button do not handle today.
- **Recommendation**: Option 3 when the user wants an exact enumeration, option 1 when a compact pattern matters more than precision; this depends on the intended use (patent claim drafting vs. library registration).
- **Affected code paths**: `crates/cxsmiles-core/src/positional.rs`, `apps/cxsmiles-yoga/src/app/results.rs`.

## H-07: Negative Set for the Natural-Product Probability

- **Question**: Which structures should stand for "not a natural product" when training and measuring the probability in `smellfish-core`?
- **Options**:
  1. `ChEMBL` molecules absent from LOTUS, as now (`docs/benchmarks/np.md`).
  2. The same set with known natural products from other collections (COCONUT) removed.
  3. Purely synthetic sets such as commercial screening libraries.
- **Consequence of each**: Option 1 contains natural products that LOTUS has not recorded, which lowers the measured AUC and teaches the model that some natural products are synthetic. Option 2 removes more of them but ties the benchmark to a second source with its own licence and update cycle. Option 3 makes the task easier than real use and overstates accuracy.
- **Recommendation**: Option 2, with the COCONUT snapshot recorded in `data/manifest.toml` like the other sources.
- **Affected code paths**: `data/build/np_benchmark.py`, `crates/bench/src/np.rs`, `docs/benchmarks/np.md`.
