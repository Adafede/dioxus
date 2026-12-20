# AI Agent Guide

## Workspace Map

### Shared Crates (`crates/`)

- `crates/ui` --- Pure-Rust Dioxus design system with flat crate-root exports:
  components (`Button`, `ButtonVariant`, `Card`, `Footer`, `Header`,
  `NoticeBar`, `NoticeTone`, `SegmentedControl`, `SegmentedControlItem`,
  `SimpleAnalyticsBadge`, `UploadZone`), `DocumentHead`, `skip_link`,
  `WebMcpConfig`, `EdamAnnotations`, `EdamTerm`, `StyleBuilder`, theme tokens
  (`ColorScheme`, `Radius`, `Shadow`, `Spacing`, `Typography`). Apps must use
  `StyleBuilder` or local style helpers instead of raw `style: "..."` strings.
- `crates/stream-io` --- Portable async chunked byte and line readers
  (`BlobCursor`, `BlobLines`, `ChunkSource`, `SliceSource`, `StreamError`).
- `crates/upload` --- Browser `BlobSource` (`wasm32`), Dioxus `FileData`
  extraction (`dispatch_file_upload`, `UploadGen`, `BROWSER_ONLY_MESSAGE`,
  `Blob`, `ExtractedFile`),
  `UploadError`, and `download_text` / `download_svg`.
- Layer 0 domain crates (`crates/{mgf,chem-depict,cxsmiles-core,json-count-core,lipid-core,mgf-analysis-core,ms,smellfish-core,stats-core}`)
  --- Pure-Rust (`ZERO` `dioxus`/`web-sys`) parsers, chemistry, classification,
  recalibration, and evidence models consumed by `apps/`.
- `crates/workspace-gates` --- `tests/gate_consistency/` holding repository-wide
  structural, documentation, and ratchet integration tests.
- `crates/bench` --- host-only parity against the pinned RDKit oracle
  (`oracle/`, `crates/bench/golden/`) and the `SCIENCE_FLOOR_*` ratchets in
  `mk.local`; `./mk local:bench` rewrites `docs/benchmarks/parity.md`.

### Applications (`apps/`)

- `apps/index` --- Portal landing page (`wasm32`).
- `apps/json-count-rs` --- Streaming JSON key/value/type counter (`wasm32` + host
  streaming tests).
- `apps/lipid-selecto-rs` --- MGF SMILES lipid classifier, SVG grid, and MGF
  filter (`wasm32` + host library tests).
- `apps/cxsmiles-yoga` --- CX-SMILES generator for congeneric and positional
  series (`wasm32` + host graph/roundtrip tests).
- `apps/smellfish-rs` --- NP-likeness scorer with RDKit.js and serialized QLever
  SPARQL enrichment (`wasm32` + host CSV/verdict/query tests).
- `apps/mgf-precursor-erro-rs` --- MGF precursor mass-error analysis, plotting,
  and mass recalibration (`wasm32` + host parser/calibration/plotting tests).

### Excluded Standalone Binary

- `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction` --- Listed under
  `exclude` in root `Cargo.toml`, with its own `[workspace]` table and committed
  `Cargo.lock`.

## Verification and Build Commands

- Inspect all custom `cargo-make` tasks with `./mk --list` (`Makefile.toml` and
  `make/*.toml`); invoke non-default `cargo-make` tasks via `./mk local:<task>`.
- WASM bundle builds:

```bash
./mk setup-extra
./mk web-dev APP=cxsmiles-yoga
./mk web-build-all
./mk web-size
./mk local:e2e-web
dx build --profile wasm-release --platform web --package cxsmiles-yoga
```

- Excluded standalone binary checks:

```bash
cargo clippy --manifest-path apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/Cargo.toml --locked
```

## Executable Invariants (Never Break)

1. **SPDX headers**: Every `.rs` file starts with the 2-line header checked by
   `./mk local:license-headers`:
   - `// SPDX-License-Identifier: AGPL-3.0-only`
   - `// SPDX-FileCopyrightText: Contributors to the <crate-or-dioxus-apps> project`
2. **800-line file limit**: No `.rs` file in the repository (including
   `smarts-evoliposuction`) may exceed 800 lines unless explicitly justified in
   `gate_consistency::apps::OVERSIZED`.
3. **Accessibility landmarks & `Dioxus.toml` config**: Every app pairs
   `skip_link` with `id: "main-content"` (`gate_consistency::apps`), and
   `apps/*/Dioxus.toml` `asset_dir`/`watch_path` paths must exist on disk with
   an ASCII `title`.
4. **Workspace lint discipline**: Root `Cargo.toml` forbids `unsafe_code` and
   denies `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `todo`,
   `unimplemented`, `missing_assert_message`, and `clippy::pedantic` across
   libs, bins, and test targets.
5. **No ignored doctests**: `///` and `//!` fences under `apps/` and `crates/`
   must not use `ignore` (`gate_consistency::surfaces`).
6. **Documentation surface separation**: Human docs (`README.md`,
   `CHANGELOG.md`, `docs/*.md`, `.github/*.md`, `.github/ISSUE_TEMPLATE/*`,
   `.vscode/README.md`, and `.md`/`.tpl` files under `apps/` and `crates/`) must
   never cite `AGENTS.md`, `CLAUDE.md`, `AGENT_AUDIT.md`, `.github/ai`, `.mcp`,
   or `graphify`, nor use marketing fluff (`FORBIDDEN_SLOP_WORDS`, including
   `robust`, `comprehensive`, `powerful`), and all relative markdown links must
   resolve on disk; `.vscode/settings.json` and `.vscode/extensions.json` must
   likewise omit agent-surface tokens (`gate_consistency::surfaces`).
7. **Generated crate READMEs**: Crate/app `README.md` files paired with
   `README.tpl` are generated from `//!` crate docs via
   `./mk local:readme-write` and checked by `./mk local:readme-check`.
8. **Ratchets**: `COVERAGE_FAIL_UNDER_LINES` in `mk.local`, `ECHOES_MAX_APPROXIMATE` /
   `ECHOES_MAX_REUSE` (defaulted to `0` in `mk`), and `[workspace.lints.*]`
   `= "allow"` count in `Cargo.toml` may only tighten relative to base
   (`./mk ratchet`) and are verified by `gate_consistency::surfaces`.

## Audit Pitfalls to Avoid

- **Host builds skip `wasm32` branches**: Run `./mk wasm` (which invokes
  `local:lint-wasm` in one pass across all 18 wasm32 crates and apps) after
  editing `ui`, `upload`, or any app component.
- **UTF-8 BOM in uploaded text inputs**: `str::trim()` does not strip `\u{feff}`
  (`U+FEFF` is Unicode category `Cf`, not whitespace); strip leading `\u{feff}`
  explicitly at parser entry (`BlockExtractor::push_line`, `parse_csv_rows`,
  `MgfLineParser::push_line`).
- **HTML5 SVG / URL parser differentials**: Keep inline SVG sanitization strict
  against HTML5 bogus `<?xml` comments (`<`/`>` inside prolog, stripped on
  output) and `/` attribute separators, and reject leading `\` / `/\` / `\/`
  protocol-relative variants in `is_safe_href`.
- **Controlled decimal inputs**: Avoid `<input type="number">` for decimal
  mass/*m/z* fields — browsers sanitize intermediate `"256."` values to `""` on
  `input` events; use `type="text"` with `inputmode="decimal"`.
- **`nextest` skips doctests**: Run `./mk test` (nextest + `cargo test --doc`),
  never only `nextest`.
- **Duplicate detection**: `./mk echoes` rejects duplicate doctests, identical
  functions, and duplicate context blocks; extract shared parameterized helpers
  instead of copy-pasting blocks.
- **Branch symbol drift (`./mk refquiem`)**: `refquiem` fails on removed item
  names across history AND denies untouched files mentioning items whose value
  or signature changed on the branch (`[changed] level = "deny"`). Update
  doc/comment references in the same commit as signature changes, and never cite
  deleted symbol names in prose or code blocks.
- **Standalone `--locked` builds**: Always pass `--locked` to Cargo for
  `apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction` so its pinned
  `Cargo.lock` keeps compatible transitive `smiles-rs` versions across
  `smarts-rs` and `smarts-evolution`, keep CLI subcommands under `src/cli.rs` +
  `src/cli/`, and keep CSV I/O helpers in `src/results_io.rs` so each source
  file stays under 800 lines.
- **Retain `.cargo/config.toml` `smiles-parser` patch**: Keep
  `[patch."https://github.com/earth-metabolome-initiative/smiles-parser"]` so
  `./mk refquiem` can resolve historical git specs after upstream's rename to
  `smiles-rs`.
- **Inline script & badge HTML safety (`crates/ui`)**: `webmcp.rs` and
  `document.rs` must escape `<`, `>`, `&`, `\u{2028}`, `\u{2029}`, and `</` in
  inline `<script>` / JSON-LD payloads; `SimpleAnalyticsBadge` uses typed `rsx!`
  (badge plus the no-JS `noscript.gif` analytics pixel) and `is_valid_domain`
  rather than `dangerous_inner_html`.
- **`VirtualDom::rebuild_to_vec()` omits static templates**: `Mutations` debug
  output includes only dynamic attributes/slots; check `node.template` when
  asserting static template attributes in component tests.
- **QLever / WDQS burst limits (`crates/smellfish-core/src/sparql.rs`)**: Serialize
  chunked `VALUES` queries, cap transient retries to one attempt, respect HTTP
  429 responses, and never issue concurrent POST bursts against public SPARQL
  endpoints.
- **Pinned tool drift**: If `./mk tools` or `./mk tombi` reports a version
  mismatch against `mk.versions`, run `./mk setup`.
