# AGENTS.md

Rust workspace of six Dioxus WebAssembly applications (`apps/`), thirteen shared
domain, UI, and governance crates (`crates/`), and one excluded standalone CLI
binary (`apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction`).

## Commands

```bash
./mk setup                                                                                       # Install pinned toolchain and CLI gates
./mk check [-p <crate>]                                                                          # Fast loop: fmt, tombi, typos, clippy (optionally scoped)
./mk check-changed                                                                               # Inner loop scoped to affected packages + dependents
./mk fix                                                                                         # Auto-fix fmt, tombi, typos, clippy
./mk test-fast [-p <crate>]                                                                      # Workspace nextest suite (skips doctests, optionally scoped)
./mk test-changed                                                                                # Unit + integration tests scoped to affected packages
./mk test                                                                                        # Workspace nextest suite + doctests
./mk lint [-p <crate>]                                                                           # Host clippy (--all-targets --all-features -D warnings)
./mk wasm                                                                                        # Clippy + check all 17 wasm32 crates and apps in one pass (via lint-wasm)
./mk local:lint-wasm                                                                             # Underlying wasm32 clippy task invoked by ./mk wasm
./mk local:readme-check                                                                          # Verify generated README.md files match //! docs
./mk local:readme-write                                                                          # Regenerate README.md files from //! docs + panache
./mk local:bench                                                                                 # Rewrite docs/benchmarks/parity.md (RDKit parity + lipid panel, ADR-0005/0006)
./mk echoes                                                                                      # Reject duplicate doctests, functions, and blocks
./mk refquiem                                                                                    # Reject stale removed-item or untouched-branch-diff mentions
./mk mutants-diff [--iterate]                                                                    # Mutation tests scoped to branch Rust diff
./mk mutants-affected [base]                                                                     # Mutation tests on affected packages + reverse-dependents
./mk mutants-plan [--mode diff|affected|full]                                                    # Print JSON mutant/shard plan without mutating
./mk ci-fast                                                                                     # Pre-push CI subset
./mk ci-core                                                                                     # Blocking PR gates excluding mutants-diff
./mk ci                                                                                          # Full CI gate
cargo test --manifest-path apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/Cargo.toml --locked
cargo run --release -p bench --bin metabocheck -- lipid|np|masserror FILE                          # Native CLI over the same crates (docs/benchmarks/scale.md)
```

## Documentation and Configuration Index

  | Topic                                      | File                                                                       |
  | ---                                        | ---                                                                        |
  | Workspace map, invariants, and pitfalls    | [`.github/ai/AI_AGENT_GUIDE.md`](./.github/ai/AI_AGENT_GUIDE.md)           |
  | Iteration economics and verification order | [`.github/ai/AI_EFFICIENCY_GUIDE.md`](./.github/ai/AI_EFFICIENCY_GUIDE.md) |
  | Commit discipline and definition of done   | [`.github/ai/CONTRIBUTING_AI.md`](./.github/ai/CONTRIBUTING_AI.md)         |
  | Workspace architecture (human-facing)      | [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md)                           |
  | Architecture decisions (ADRs)              | [`docs/decisions/`](./docs/decisions/0001-standalone-evoliposuction-and-external-contracts.md) |
  | Open scientific questions                  | [`QUESTIONS.md`](./QUESTIONS.md)                                           |
  | MCP server configuration                   | [`.mcp.json`](./.mcp.json)                                                 |

## Knowledge Graph

When available, use the global `codebase-memory-mcp` MCP tools (`search_graph`,
`trace_path`, `get_architecture`) for symbol and dependency queries.
