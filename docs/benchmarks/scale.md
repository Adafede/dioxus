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

| Measure | One thread | Classification on 4 threads | Extraction and classification on 4 threads |
| --- | --- | --- | --- |
| Wall time | 200 s (about 5,000 records/s) | 78 s (about 12,800 records/s) | 69 s (about 14,600 records/s) |
| Peak resident memory | 355 MB | 357 MB | 646 MB |
| Records found in the LMSD index | 999,940 | 999,940 | 999,940 |

Machine: 4-core x86_64 cloud container, release profile. Nearly all of the
time is SMILES parsing and structure-key computation; the index lookup itself
is a binary search.

The first 50,000-record batch goes through one extractor, which settles the
format and skips a column header. After that, each batch of SMILES lines is
cut into 500-line slices. Every core extracts and classifies the next unclaimed
slice, and the rows are written in input order. The output is byte-identical
to the single-extractor path. The last two columns were measured on a slower
day than the first. Measured back to back on that day, the previous binary
took 99.8 s and this one 68.6 s. The extra memory is per-thread allocator
arenas. MGF input keeps one extractor, because a block spans many lines; only
its classification runs in parallel.

## lipid-selecto page responsiveness on 50,000 SMILES rows

Input: 50,000 lines drawn at random from the 204 example lipids and four
non-lipids, one name column. Served from the release `dx` build, uploaded
through the file input in headless Chromium (Playwright). Long tasks are
`PerformanceObserver` `longtask` entries (over 50 ms) from upload to the
"Done" status.

| Path | Wall time | Long tasks | Longest | Blocked in total |
| --- | --- | --- | --- | --- |
| Before ADR-0008 (500-block chunks on the page) | 9.1 s | 102 | 200 ms | 7.8 s |
| Web Worker (ADR-0008) | 9.0 s | 2 | 184 ms | 0.3 s |
| Page fallback, 8 ms budget (worker script blocked) | 12.7 s | 2 | 167 ms | 0.3 s |

## `metabocheck masserror` on the MultiMS2 example

The 43,728-spectrum MGF the mgf-precursor-erro-rs example loads took 1.2 s.
