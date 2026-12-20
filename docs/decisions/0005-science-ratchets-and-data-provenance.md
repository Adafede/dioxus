# ADR-0005: Science Ratchets and Data Provenance

## Context

Every quality gate in this workspace checked engineering properties: formatting, lints, coverage, mutation scores, documentation. None of them checked whether a scientific output was right. A lipid class, an Ertl score or a mass error could change, or be wrong from the start, while `./mk ci` stayed green.

The first measurement under this ADR found two such cases at once:

- The Ertl NP-likeness score in `smellfish-core` agreed with RDKit's `npscorer` on 0 of 904 molecules. The count-weighted default mode is about twice the published scale. The distinct-bit mode runs 0.1 to 0.7 above it, which matches fragment collisions in the folded model table.
- Of the LIPID MAPS class SMARTS in `lipid-core`, `chematic` and RDKit gave the same answer on all 86 classes for 774 of 904 molecules. Two SMARTS do not parse in RDKit at all.

## Decision

1. **A pinned oracle.** `oracle/requirements.txt` pins RDKit. `oracle/build_panel.py` builds a fixed, seeded panel (`oracle/panel.tsv`) from three sources: the curated lipid examples, a category-stratified LMSD sample, and ChEMBL decoys. `oracle/generate.py` writes RDKit results for the panel into `crates/bench/golden/`. Both are committed, and regenerating them gives no diff; the `oracle` CI job checks this.
2. **A host-only `bench` crate.** It recomputes the golden quantities with the workspace code and reports agreement rates. The `bench` binary writes `docs/benchmarks/parity.md`, and the crate's test fails when that page is stale.
3. **Science ratchets.** Each rate has a `SCIENCE_FLOOR_<NAME>_PERMILLE` in `mk.local`. The `bench` test fails when a rate falls below its floor. The `science` module of `workspace-gates` fails when a floor drops below the minimum committed there, so lowering a floor means editing two files in one reviewed change. Floors start at the measured value, including zero, and only go up.
4. **Data provenance.** `data/manifest.toml` records the URL, version, licence, retrieval date and SHA-256 of every external dataset. `data/fetch.sh` downloads into `target/bench-data/` and verifies the checksums. Third-party data is not committed, apart from the panel's few hundred SMILES rows, which keep their licence notices.
5. **No claim without a benchmark.** A rate, accuracy or agreement stated in documentation or UI text must come from a page under `docs/benchmarks/`.

## Consequences

- A change that moves a scientific output now changes a committed report and, if it makes things worse, fails `./mk test`.
- The goldens depend on one RDKit release. Moving to a new one is a deliberate change: update the pin, regenerate, and review the report diff.
- LIPID MAPS publishes only the current release at a fixed URL, so the LMSD checksum changes with each release. Updating it means rebuilding the panel and goldens in the same change.
- The `oracle` CI job needs PyPI to install RDKit. The other jobs do not depend on Python.

## Alternatives Rejected

- **RDKit as a runtime dependency.** RDKit stays an oracle. The apps run on `chematic` in WebAssembly, and the point is to measure that engine, not to replace it.
- **Committing full LMSD, LOTUS or ChEMBL extracts.** These are rejected on size and licence grounds. Derived indexes that ship with an app are built reproducibly from the manifest instead.
- **Floors in a separate file.** The coverage ratchet already lives in `mk.local`, and one place for all ratchets is easier to review.
