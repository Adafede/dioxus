# ADR-0006: Lipid Classification by LMSD Lookup, Then Curated Rules

## Context

`lipid-core` assigned LIPID MAPS classes with SMARTS found by a genetic algorithm (`smarts-evoliposuction`) and selected on LMSD itself. ADR-0005's benchmark measured them over all of LMSD and 5,000 ChEMBL decoys (`docs/benchmarks/lipid.md`):

- their primary class matched the LMSD main class for 45.4% of records;
- they called 79.0% of the decoys a lipid.

The algorithm optimised a per-class match score, not the class a reader sees after the priority order picks one, and it never saw a non-lipid. The SMARTS are also hard to review: several match any long chain.

Most structures users load are already in LMSD, where the class is a recorded fact rather than a prediction.

## Decision

1. **Look up first.** `crates/bench/src/bin/build-lmsd-index.rs` builds `apps/lipid-selecto-rs/public/lmsd_index.bin` from the LMSD release in `data/manifest.toml`. Each record is keyed by four hashes:
   - the normalised isomeric structure key (`chem_depict::structure_keys`);
   - its connectivity-only variant;
   - the full `InChIKey`;
   - the first `InChIKey` block.

   `lipid_core::lookup::LmsdIndex` returns the most specific match with its LM_ID and match kind, and says when the records sharing a key disagree on the class. The index source string carries the LMSD licence (CC BY 4.0), retrieval date and checksum, and a `bench` test checks it against the manifest.

   `InChIKey`s come only from the input's `INCHIKEY=` field. `chematic`'s `InChI` does not match the standard one, so structure keys are computed from SMILES instead.
2. **Curated rules for the rest.** `crates/lipid-core/src/chemical_class/curated.rules` is an ordered, commented list of main-class rules written from the LIPID MAPS class definitions. Each rule is a set of required SMARTS, an optional set of excluded SMARTS and an optional carbon range, and the first matching rule wins. Specific classes come before general ones, for example glycerophospholipids before glycerolipids and hopanoids before sterols. Rules were tuned on the LMSD records whose first `InChIKey` block has an even CRC-32, and the benchmark reports both halves.
3. **The evolved SMARTS stay as data.** `lipid_core::legacy` keeps them reachable so the benchmark can compare. They no longer drive classification, and custom class lists still use the SMARTS path.
4. **The app shows provenance.** lipid-selecto fetches the index once per page. Each card shows the LM_ID and match kind, or that the class comes from the curated rules, and the summary counts both. If the index cannot be loaded, the status line says so and the rules alone are used.
5. **Ratchets.** `LIPID_RULES_MAIN`, `LIPID_RULES_DECOY_CLEAN` and `LIPID_LOOKUP_MAIN` in `mk.local` hold the panel figures (`docs/benchmarks/parity.md`) under ADR-0005.

## Consequences

- On all of LMSD the curated rules give the main class for 88.6% of records (88.8% on the held-out half) and call 5.3% of ChEMBL decoys a lipid. Some of those decoys are steroids and terpenoids that LIPID MAPS itself would class as lipids.
- The lookup path is only as current as the committed index. A new LMSD release means rebuilding it with the manifest and panel in one change.
- The asset adds 2.5 MB to the app, about 1.6 MB compressed, fetched once and only when a file is classified.
- Writing a rule is now a review task, not a search run. A rule that helps one class and hurts another shows up in the per-category and confusion tables of `lipid.md`.

## Alternatives Rejected

- **Re-running the genetic search with decoys.** This might improve the per-class scores, but it would leave the class-priority problem and the opacity in place. The search tool is kept for research (ADR-0001).
- **Machine-learned classifiers.** They would need a model asset and calibration in the browser, and they explain their answers less well than rules for a database whose classes are defined by structural rules.
