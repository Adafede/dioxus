# ADR-0008: Classification and Recalibration Fits in Web Workers

## Context

lipid-selecto classified uploaded structures on the page's only thread, in
fixed chunks of 500 blocks with a yield between chunks. The cost per block
varies by orders of magnitude: a fatty acid takes microseconds, while a large
glycolipid needs structure keys and curated SMARTS checks. A chunk could hold
the thread for 200 ms. On a 50,000-row SMILES file the page ran 102 tasks over
50 ms and was blocked for 7.8 s in total, so clicks and scrolling stalled
throughout.

`dx` 0.7 builds one wasm module and one JavaScript glue file per app, with no
second entry point for a worker.

## Decision

1. **The worker loads the app's own module.** `public/lipid_worker.js` is a
   module worker. It imports the glue file named in its `?module=` parameter,
   then fetches `lmsd_index.bin` from its own directory. Importing the glue
   runs `main`. `main` returns at once when there is no `window`, so the UI
   never mounts in the worker. The worker then calls two exports of
   `lipid_selecto_rs`: `lipid_worker_load_index` and `lipid_worker_classify`.
   The script is served from `public/`, next to `index.html`. A blob-URL
   worker would not work, because the glue fetches the wasm by a path that
   cannot resolve against a `blob:` URL.
2. **Blocks cross as bytes.** `lipid_core::{encode_request, classify_request,
   apply_response}` pack the fields classification reads and the fields it
   writes. A test checks that classifying through this round trip leaves every
   block as in-place classification does. The parsed molecule is not carried
   back; the gallery parses SMILES again for the structures it draws.
3. **Replies are matched by id.** Each request carries an id, and one handler
   settles the request with that id. An upload that replaces a running one
   therefore cannot receive its replies. Requests hold 2,000 blocks, so
   progress and cancellation checks keep running.
4. **Fallback on the page.** If the worker does not report ready within 30 s,
   or fails, classification runs on the page and yields after every 8 ms of
   work instead of every 500 blocks. A console warning names the cause.
5. **The page side is shared.** `upload::ByteWorker` starts a module worker
   once per script, sends bytes and returns the reply bytes. Both apps that
   use a worker go through it. mgf-precursor-erro-rs uses it for its two
   cross-validated fits: twelve Theil–Sen lines over up to 2,000 points
   each. `public/mgf_worker.js` calls `mgf_worker_fit`, and
   `mgf_analysis_core::{encode_fit_request, fit_request,
   decode_fit_response}` carry the points and the fits. A test checks that
   the round trip gives the fits computed on the page. The fits are now
   computed once per file, after reading; the summary used to refit the
   precursor line on every render. When the worker fails, the fits run on
   the page and the status line says why.

## Consequences

Measured in headless Chromium on a 50,000-row SMILES file
(`docs/benchmarks/scale.md`):

| Path | Wall time | Tasks over 50 ms | Blocked time |
| --- | --- | --- | --- |
| Before (500-block chunks on the page) | 9.1 s | 102 | 7.8 s |
| Worker | 9.0 s | 2 | 0.3 s |
| Fallback (8 ms budget on the page) | 12.7 s | 2 | 0.3 s |

- The two remaining long tasks run file reading, extraction and the gallery
  build. Extraction parses SMILES on the page, and the gallery depicts 96
  structures.
- The worker compiles the wasm module a second time and holds its own copy of
  the 2.5 MB index.
- On the 43,728-spectrum MultiMS2 example, mgf-precursor-erro-rs went from a
  1,480 ms longest task and 2.7 s blocked to 514 ms and 1.5 s. The remaining
  long tasks are file reading and chart rendering on the page.
- smellfish still computes on the page. It mostly waits on network queries
  and RDKit.js depiction, and it yields after every molecule.

## Alternatives Rejected

- **A separate worker crate with its own wasm module.** `dx` cannot bundle a
  second entry point, and a hand-built module would duplicate the
  classification code in a second artifact that must stay in step.
- **Shared-memory threads (`wasm-bindgen-rayon`).** They need cross-origin
  isolation headers, which GitHub Pages does not serve.
- **Only the time-budgeted scheduler.** It removes the stalls, but it is 40%
  slower than the worker, and it keeps the work on the thread that handles
  input.
