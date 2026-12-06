# ADR-0004: CX-SMILES Linear Pendant Splitting and Streaming JSON Empty-Document Semantics

## Context

Two domain behaviors require explicit specification decisions rather than implicit heuristics:
1. How `cxsmiles-core` encodes multi-atom linear substituents attached at varying ring positions (`m:` positional variation).
2. How `json-count-core` classifies an empty or whitespace-only upload versus truncated JSON values.

## Decision

1. **CX-SMILES `m:` linear pendant splitting (`crates/cxsmiles-core`)**: Multi-atom substituents whose attachment atom has one internal neighbor (such as `-C#N`, `-C=O`, `-OCH3`) are emitted as a detached attachment root plus tail fragment so single-bond vs double/triple-bond orders at the variable attachment remain explicit in the positional representation and round-trip deterministically.
2. **JSON empty-document handling vs value-level EOF (`crates/json-count-core`)**:
   - An entirely empty or whitespace-only top-level stream returns `Ok(Vec::new())` (zero columns) as a deliberate UX relaxation documented in `json-count-core`.
   - Any truncated value after a key or delimiter (`{"a":`, `{"a"`, `{"a":1,`, `[{"a":1},`) returns `JsonCountError::UnexpectedEof` without mutating column counts.
   - Container nesting depth is bounded at `1_024` frames (`JsonCountError::MaxDepthExceeded`) to guarantee bounded WASM memory.

## Consequences

- `cxsmiles-core` consumers see deterministic round-trip enumeration across bond orders `1`, `2`, and `3`, while `m:` output for multi-atom linear substituents uses split fragments rather than single-fragment notation.
- `json-count-core` prevents unbounded stack growth and partial-key corruption while treating blank uploads as zero columns.

## Alternatives Rejected

- **Single-fragment `m:` representation without bond-order splitting**: Deferred because round-trip reattachment of `[*]=O` and `[*]#N` requires preserving attachment bond order.
- **Rejecting completely empty top-level files as `UnexpectedEof`**: Rejected to preserve non-error UX when users clear or upload a blank file; truncated non-empty JSON remains strictly rejected.
