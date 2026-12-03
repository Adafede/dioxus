# Technical Debt & Ratchet Ledger

Every unavoidable lint suppression, duplicate-dependency skip, echoes/coverage
ratchet, or mutation exclusion in this repository is recorded here with its
reason, owner, and removal condition.

## Active Exceptions

  | Location                                                                              | Gate / Lint                                                                                                                                                                                                                       | Reason                                                                                                                                                                                                                                                                              | Owner      | Removal Condition                                                                                                         |
  | ---                                                                                   | ---                                                                                                                                                                                                                               | ---                                                                                                                                                                                                                                                                                 | ---        | ---                                                                                                                       |
  | `Cargo.toml` (`[workspace.lints.clippy]`)                                             | `multiple_crate_versions = "allow"`                                                                                                                                                                                               | Dioxus optional subsystems pull in two versions of `const-serialize` (`0.7.2` vs `0.8.0-alpha`); duplicate versions are audited and gated with exact reasons in `deny.toml`.                                                                                                        | `@Adafede` | Upstream `dioxus` / `manganis` unification of `const-serialize`.                                                          |
  | `Cargo.toml` (`[workspace.lints.clippy]`)                                             | `suboptimal_flops = "allow"`                                                                                                                                                                                                      | Fires on 6 plot-axis padding expressions (`min - span * 0.05`); FMA changes last-bit rounding for a cold once-per-plot calculation.                                                                                                                                                 | `@Adafede` | Permanent (intentional floating-point semantics).                                                                         |
  | `Cargo.toml` (`[workspace.lints.clippy]`)                                             | `redundant_pub_crate = "allow"`                                                                                                                                                                                                   | Contradicts `rustc`'s `unreachable_pub = "deny"` (one demands `pub(crate)`, the other `pub`).                                                                                                                                                                                       | `@Adafede` | Upstream `clippy` / `rustc` lint reconciliation.                                                                          |
  | `deny.toml` (`[bans] skip`)                                                           | 15 skipped duplicate crate names (`const-serialize`, `const-serialize-macro`, `miniz_oxide`, `getrandom`, `syn`, `winnow`, `rustc-hash`, `windows-sys`, `jni`, `jni-sys`, `r-efi`, `thiserror`, `thiserror-impl`, `wasm-streams`, `gloo-timers`) | Transitive version splits across `dioxus` 0.7 optional desktop/mobile feature sets and `lotus-search` git dependency, plus `gloo-timers` (`0.3` in `dioxus-web` and `lotus-search` vs `0.4` in this workspace). | `@Adafede` | Remove individual entries as `dioxus` and upstream git dependencies upgrade; `cargo deny` warns on unnecessary skips. |
  | `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/Cargo.toml` (`[lints.clippy]`) | `multiple_crate_versions = "allow"`                                                                                                                                                                                               | Upstream transitive dependency splits across `smarts-evolution`, `smarts-rs`, and `zip` in this excluded standalone binary; must also be built/tested with `--locked` while upstream `smarts-rs` `main` targets `smiles-rs` 0.2.1 and `smarts-evolution` targets `smiles-rs` 0.1.5. | `@Adafede` | Remove when upstream `smarts-evolution` and `smarts-rs` converge on a single `smiles-rs` release.                         |
  | `.cargo/mutants.toml` (`exclude_globs`)                                               | 7 path globs (`**/build.rs`, `**/main.rs`, `**/app.rs`, `**/app/**`, `**/examples.rs`, `**/plotting/**`, `**/wasm_entry.rs`)                                                    | Build scripts, Dioxus RSX/SVG rendering components, and `wasm32`-only `Blob`/`Signal` glue (`wasm_entry.rs`) that cannot be linked or meaningfully asserted in host unit tests. Pure logic lives in `MUTANTS_PACKAGES=(json-count-core cxsmiles-core stream-io mgf chem-depict)`. | `@Adafede` | Keep scoped to pure UI/WASM entry glue; run `./mk local:mutants-ui` or `./mk local:mutants-mgf` for opt-in UI/app sweeps. |

## Ratchet Floors (`mk.local`)

- `COVERAGE_FAIL_UNDER_LINES="82"`
- `ECHOES_MAX_APPROXIMATE=0`
- `ECHOES_MAX_REUSE=0`
- `Cargo.toml` lint `allow` count: `3`
- `MUTANTS_PACKAGES=(json-count-core cxsmiles-core stream-io mgf chem-depict)`

## Open Decisions (Hard Invariants)

1. **Historical `smiles-parser` git patch (`.cargo/config.toml`)**: Retained so
   branch-history checks (`./mk refquiem`) can resolve earlier git specs after
   upstream renamed `smiles-parser` to `smiles-rs`.
2. **External data, wire, and URL contracts**: MGF (`BEGIN IONS` / `END IONS`,
   `PEPMASS`, `PRECURSOR_MZ`, `COMMENT=LIPID_MAPS_*`), CX-SMILES (`|...|`),
   LIPID MAPS LMSD SDF/TSV columns and ZIP download URL, SPARQL endpoints
   (QLever / WDQS), and Simple Analytics no-JS pixel domain config remain unchanged.
3. **Standalone `smarts-evoliposuction` lockfile pins**: `smarts-evolution` and
   `smarts-rs` float on `branch = "main"` while upstream `smarts-rs` uses a
   different `smiles-rs` version than `smarts-evolution`; build and test
   `smarts-evoliposuction` with `--locked` unless regenerating its lockfile
   together with upstream alignment.
