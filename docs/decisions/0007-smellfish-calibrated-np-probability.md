# ADR-0007: smellfish Verdicts from LOTUS Records and a Calibrated NP Probability

## Context

smellfish gave each molecule a verdict from a hand-written decision tree. Its inputs were the Ertl score at fixed cut-offs (+2, +1, 0, −2), counts of natural and synthetic Ertl groups, LOTUS 1%-prevalence scaffolds and database hits. Nobody fitted the cut-offs or the branch order to data, and the labels ("Smells fishy", "Citation needed", "Likely novel NP") claimed more than the evidence showed. A reader could not tell how often a "Likely" molecule was in fact a natural product.

Two kinds of evidence were mixed in the tree:

- a LOTUS organism record is a recorded fact about the molecule;
- the structure-based signals are a prediction.

## Decision

1. **A LOTUS record is reported as a fact.** A molecule with a referenced, non-deprecated LOTUS occurrence is "Known NP (LOTUS record)". Two cases are cautions instead:
   - the record belongs to another stereoisomer only;
   - the structure scores synthetic-like (p < 0.2), which may mean a contaminant or a wrong record.
2. **Otherwise the verdict is a calibrated probability.** `smellfish_core::np_probability` is a logistic regression over the Ertl score and eleven descriptors of the parent fragment: the share of its fragments the Ertl model knows, Fsp3, ring count, aromatic and heteroatom fractions, size, and natural and synthetic Ertl group counts. The verdict bands are fixed on the probability scale:

   | Band | Category |
   | --- | --- |
   | p ≥ 0.8 | NP-like structure (`Likely`) |
   | 0.5 ≤ p < 0.8 | Leans NP-like (`Neutral`) |
   | 0.2 ≤ p < 0.5 | Leans synthetic-like (`Caution`) |
   | p < 0.2 | Synthetic-like structure (`Synthetic`) |

   When less than half the molecule's Ertl fragments are in the model, the verdict says the structure is outside the model's coverage (`Skeptical`) and does not use the band.
3. **Training and validation live in `crates/bench`.** `bench np` fits the model on LOTUS natural products against ChEMBL molecules absent from LOTUS (`data/manifest.toml`). Natural products are taken one per InChIKey connectivity block. It splits the molecules into five folds by Bemis–Murcko scaffold, fits on four and writes `docs/benchmarks/np.md` for the fifth. The coefficients ship as `crates/smellfish-core/data/np_probability.tsv`. A 2,000-molecule sample of the held-out fold is committed as `oracle/np_holdout.tsv`, and the `NP_AUC` and `NP_BRIER_SKILL` floors of ADR-0005 apply to it.
4. **The prior is stated.** Training uses equal class sizes, so p assumes a 1:1 prior. The benchmark page gives the log-odds shift for other priors.
5. **Wording.** Category names describe the structure, never the submitter: `Fishy` becomes `Synthetic` (`synthetic-like` in CSV, `.verdict-synthetic` in CSS). The CSV gains an `np_probability` column after `np_confidence`.

## Consequences

- On the held-out fold the model reaches AUC 0.971 and Brier skill 0.759. The Ertl score alone, refitted as a probability, reaches AUC 0.965 and Brier skill 0.726. Most of the gain over the old tree is calibration, not ranking: the extra descriptors add little.
- Motif counts no longer change the verdict directly. They are model features, and the evidence notes and chemist's checklist still list them.
- Negatives come from ChEMBL, which holds natural products not in LOTUS. Measured AUC is therefore a lower bound on separation from synthetic chemistry, and p near 0.5 for a ChEMBL compound is not evidence of an error.
- Retraining changes verdicts. Any change to the features, data or bands must go through `bench np`, and the floors must hold.

## Alternatives Rejected

- **Keeping the tree with fitted cut-offs.** Fitting four Ertl thresholds and branch orders gives a model with more knobs and no probability.
- **Gradient-boosted trees or fingerprint models.** They may rank slightly better, but they need a larger asset in the browser and are harder to read. The transparent model already sits near the Ertl ceiling on this data.
- **Shipping a LOTUS structure index for offline lookup.** LOTUS stays a live SPARQL source by decision of the maintainers. The dump is used only to train and benchmark.
