# ADR-0004: CX-SMILES Single-Fragment Attachments and Streaming JSON Empty-Document Semantics

## Context

Two domain behaviors require explicit specification decisions rather than implicit heuristics:
1. How `cxsmiles-core` encodes substituents attached at varying ring positions (`m:` positional variation) and repeating units (`Sg:n`).
2. How `json-count-core` classifies an empty or whitespace-only upload versus truncated JSON values.

## Decision

1. **CX-SMILES `m:` and `Sg:n` output (`crates/cxsmiles-core`)**:
   - Each variable substituent is emitted as one fragment, `[*]<substituent>` (for example `[*]OC(C)=O`, `[*]C#N`), with the `m:` list naming the star and its candidate ring atoms.
   - The bond from the scaffold to a variable substituent must be single. A substituent joined by a double or triple bond (for example a ring carbonyl) returns `CxError::MultipleBondAttachment`, because CX-SMILES readers attach `m:` groups with a single bond and would silently drop the bond order.
   - Repeating units carry explicit crossing bonds, `Sg:n:<atoms>:<min-max>:ht:<b1>,<b2>::`, numbered in the bond order `RDKit` uses for the emitted SMILES text (chain and branch bonds in reading order, then ring-closure bonds). When the two crossing bonds cannot be numbered, the extension falls back to `:ht|` without bond indices.
   - The output is checked by an independent reader: `oracle/markush.py` parses and enumerates every emitted string with `RDKit`, and `docs/benchmarks/markush.md` reports parse rate, recall and precision of the enumeration against the input series, with floors `CXSMILES_PARSE`, `CXSMILES_RECALL` and `CXSMILES_PRECISION` (ADR-0005).
2. **JSON empty-document handling vs value-level EOF (`crates/json-count-core`)**:
   - An entirely empty or whitespace-only top-level stream returns `Ok(Vec::new())` (zero columns) as a deliberate UX relaxation documented in `json-count-core`.
   - Any truncated value after a key or delimiter (`{"a":`, `{"a"`, `{"a":1,`, `[{"a":1},`) returns `JsonCountError::UnexpectedEof` without mutating column counts.
   - Container nesting depth is bounded at `1_024` frames (`JsonCountError::MaxDepthExceeded`) to guarantee bounded WASM memory.

## Consequences

- `cxsmiles-core` output reads back in `RDKit` with the intended attachment and repeat semantics. Series whose variable group needs a multiple bond to the scaffold are refused instead of encoded with a wrong bond.
- `m:` cannot tie two moving groups together, so a series with two independent moving groups over-generates on enumeration; this shows up as lost precision in `docs/benchmarks/markush.md` rather than being hidden.
- `json-count-core` prevents unbounded stack growth and partial-key corruption while treating blank uploads as zero columns.

## Alternatives Rejected

- **Splitting a pendant into a detached attachment atom plus a tail fragment** to keep double and triple attachment bonds: `RDKit` attaches every `m:` fragment with a single bond, so `[*]=O` reads back as a hydroxyl and the split tail is enumerated as an unbonded fragment. An earlier version of this crate did this; its own round-trip check agreed with itself, while `RDKit` read 0 of 3 benzaldehydes and benzonitriles correctly.
- **Leaving `Sg` crossing bonds implicit**: `RDKit` infers them only for simple cases and fails with "can only handle SRUs with two or four bonds" on others.
- **Rejecting completely empty top-level files as `UnexpectedEof`**: Rejected to preserve non-error UX when users clear or upload a blank file; truncated non-empty JSON remains strictly rejected.
