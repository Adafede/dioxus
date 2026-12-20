# Scale

Measured by hand, not generated: timings depend on the machine, so they are a
record rather than a ratchet. Re-measure with the commands below after a change
that could affect throughput.

## `metabocheck lipid` on 10⁶ SMILES records

Input: the 50,070 LMSD records with a SMILES (`target/bench-data/lmsd.tsv`, see
`data/fetch.sh`) repeated to 1,000,000 lines, 128 MB.

```bash
cargo build --release -p bench --bin metabocheck
target/release/metabocheck lipid million.smi > million.tsv
```

| Measure | Result |
| --- | --- |
| Wall time | 200 s (about 5,000 records/s, one thread) |
| Peak resident memory | 355 MB |
| Records found in the LMSD index | 999,940 |

Machine: 4-core x86_64 cloud container, release profile. Nearly all of the
time is SMILES parsing and structure-key computation; the index lookup itself is
a binary search.

## `metabocheck masserror` on the MultiMS2 example

The 43,728-spectrum MGF the mgf-precursor-erro-rs example loads took 1.2 s.
