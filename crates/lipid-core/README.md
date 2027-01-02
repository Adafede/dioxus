# lipid-core

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

Pure-Rust LIPID MAPS lipid classification, MGF/SMILES extraction, and export
filtering.

Moves the core chemistry, SMARTS matching, MGF block state machine, metadata
tagging, and export builders out of the Dioxus browser shell.

## Lookup-First Classification & Memory Layout

Classification checks an LMSD index first ([`lookup::LmsdIndex`], via
[`classify_blocks_with_index`]) and falls back to an ordered list of curated
LIPID MAPS main-class rules. The older genetic-algorithm SMARTS are kept in
[`legacy`] for comparison (ADR-0006; accuracy in `docs/benchmarks/lipid.md`).

- **Contiguous arena (`LmsdIndex`)**: stores every LM identifier inside one
  packed `String` arena indexed by `(offset: u32, len: u16)` entries rather than
  allocating one `String` per lipid record, paired with sorted 64-bit FNV-1a key
  tables queried in `O(log N)` time.
- **Exact-first keying**: `LmsdIndex::lookup_molecule` skips connectivity key
  construction whenever an exact isomeric or full-`InChIKey` match hits.
- **Deduplicated curated SMARTS**: `curated.rules` compiles unique expanded
  SMARTS expressions once into a shared query pool, memoises per-molecule
  results in a stack `[u8; 128]` array (falling back to heap only past 128
  unique queries), and skips `aromatize` when `|E| < |V|` with no aromatic
  flags.
- **Column-order heuristic**: `parse_smiles_line` tests the second column first
  when the first column is identifier-shaped and the second is not.

## Example

```rust
use lipid_core::{
    BlockExtractor, build_analysis_from_classified, classify_blocks, lmsd_classes,
};

let input = "CCCCCCCCCCCCCCCC(=O)O\tpalmitic_acid\nCCO\tethanol\n";
let mut extractor = BlockExtractor::default();
for line in input.lines() {
    extractor.push_line(line);
}
let mut blocks = extractor.finish();
let classes = lmsd_classes();
classify_blocks(&mut blocks, classes);
let analysis = build_analysis_from_classified(blocks, 16, classes);
assert_eq!(analysis.summary.total_items, 2);
assert_eq!(analysis.summary.lipid_items, 1);
assert!(analysis.blocks[0].is_lipid());
assert_eq!(classes.len(), 86);
```

## License

`AGPL-3.0-only` --- see
[`LICENSE`](https://github.com/Adafede/dioxus/blob/main/LICENSE) for details.
