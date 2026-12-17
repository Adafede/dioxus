# Changelog

## Unreleased

Pre-release workspace; versioned release notes begin at the first tagged release.

- `lipid-core`: degenerate GA-evolved LMSD SMARTS (listed in
  `DISABLED_CLASS_CODES`) no longer assign classes. Structures that matched
  only those rules (e.g. fatty nitriles, acyltrehaloses) are now unclassified
  or fall back to another family. Formula-only `XX00` fallback is unchanged.
- `smellfish-core`/`smellfish-rs`: LOTUS 1%-prevalence scaffolds without a ring
  or with fewer than 7 heavy atoms are ignored as NP evidence.
