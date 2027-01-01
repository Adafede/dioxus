# Changelog

## Unreleased

Pre-release workspace; versioned release notes begin at the first tagged release.

- All apps share one page layout and type scale. Inter and JetBrains Mono are
  bundled with `ui`, so no font host is contacted. The upload area no longer
  stays dimmed after a file has been read.
- `lipid-core`: degenerate GA-evolved LMSD SMARTS (listed in
  `DISABLED_CLASS_CODES`) no longer assign classes. Structures that matched
  only those rules (e.g. fatty nitriles, acyltrehaloses) are now unclassified
  or fall back to another family. Formula-only `XX00` fallback is unchanged.
- `smellfish-core`/`smellfish-rs`: LOTUS 1%-prevalence scaffolds without a ring
  or with fewer than 7 heavy atoms are ignored as NP evidence.
- `mgf`: an MSP `MW:` value is no longer taken as the monoisotopic reference
  mass. mzML `referenceableParamGroupRef` elements are applied, and integer
  binary arrays are refused instead of being decoded as floats.
- `mgf-analysis-core`: a spectrum without an adduct is scored with the protons
  its drawn charge still lacks, so a structure drawn as an ion is no longer
  off by a proton mass; such spectra are counted in `assumed_proton_adducts`.
  `MOLECULEMASS` takes part in the reference-mass conflict check, and peak
  lines without an intensity are recalibrated.
- `smellfish-core`: the natural-product probability no longer uses the LOTUS
  scaffold count and was refitted with twelve features, so probabilities
  change slightly. Rows that fail to parse are exported as `error`.
- `lipid-core`: curated rules match after aromaticity perception, so the class
  no longer depends on how aromatic rings are written, and aryl amides with an
  acyl chain of eight or more carbons are fatty amides (FA08). Main-class
  agreement with LMSD is 90.0% (`docs/benchmarks/lipid.md`).
