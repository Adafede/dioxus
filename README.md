# dioxus-apps

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)
[![Dependency
review](https://github.com/Adafede/dioxus/actions/workflows/dependency-review.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/dependency-review.yml)

Cargo workspace for six client-side Dioxus WebAssembly applications in chemistry
and mass spectrometry, backed by shared domain and UI crates under `crates/` and
pinned to Rust `1.100.1` via `rust-toolchain.toml` (MSRV `1.100.0`).

The goal is to let a researcher check annotated metabolomics data in the
browser, without uploading it: are the precursor masses right, which lipid
classes are present, and which compounds look like natural products. Every
accuracy figure the tools rely on is measured in this repository against a
reference (RDKit, LIPID MAPS, ChEMBL) and reported under `docs/benchmarks/`;
the floors in `mk.local` stop a change from making them worse (ADR-0005).
json-count-rs is a general utility that shares the workspace, not part of
that goal.

- **index**: accessible landing page linking all applications in the suite.
- **json-count-rs**: streaming non-empty leaf value counter per JSON key for
  uploaded JSON files.
- **mgf-precursor-erro-rs**: precursor mass-error analysis in Da and ppm
  for MGF and MSP files, and fragment *m/z* recalibration fitted on peaks
  annotated with a unique sub-formula, with its held-out error.
- **lipid-selecto-rs**: browser-side MGF/SMILES lipid classification and
  filtering: an LMSD lookup by structure key or `InChIKey`, then curated
  LIPID MAPS main-class rules for structures not in LMSD (see *Known
  limitations*).
- **cxsmiles-yoga**: CX-SMILES generator and coordinate depiction tool
  collapsing positional isomers (`m:`) and variable-length repeats (`Sg:n:`).
- **smellfish-rs**: natural-product likeness scoring combining Ertl
  fragment-contribution NP-likeness scores, RDKit.js descriptors, and QLever/LOTUS literature/SPARQL enrichment.

## Prerequisites

Install the pinned toolchain, `cargo-make`, `cargo-nextest`, `cargo-readme`,
`panache`, and all verification tools:

```bash
./mk setup
```

To install optional app development tools such as `dx` (`dioxus-cli`, pinned to
match `Cargo.lock`) for serving and bundling WASM apps locally:

```bash
./mk setup-extra
```

## Workspace structure

```text
dioxus/
├── Cargo.toml                workspace root
├── rust-toolchain.toml       pinned compiler, components, and wasm32 target
├── prek.toml                 git hooks calling ./mk gates
├── .github/                  CI workflows, governance, and templates
├── apps/
│   ├── index/                landing page (WASM + host tests)
│   ├── json-count-rs/        streaming JSON field counter (WASM + host tests)
│   ├── lipid-selecto-rs/     lipid classification & filtering (WASM + host tests;
│   │                         offline SMARTS generator under lipidmaps/smarts-evoliposuction)
│   ├── mgf-precursor-erro-rs/ MGF precursor mass-error analysis (WASM + rlib)
│   ├── smellfish-rs/         NP-likeness scoring and LOTUS/QLever lookup (WASM + host tests)
│   └── cxsmiles-yoga/        CX-SMILES generation from related structures (WASM + host tests)
└── crates/
    ├── stream-io/            async byte and line streaming (BlobCursor, BlobLines, ChunkSource)
    ├── upload/               browser BlobSource, Dioxus FileData extraction, DOM downloads
    ├── ui/                   Dioxus components, StyleBuilder, and theme tokens
    ├── mgf/                  streaming MGF, MSP and mzML readers, header/peak model
    ├── chem-depict/          panic-guarded SMILES parsing, lookup keys, 2D SVG depiction
    ├── cxsmiles-core/        CX-SMILES positional and repeating series synthesis
    ├── json-count-core/      streaming JSON non-empty field counter and result sorting
    ├── lipid-core/           LIPID MAPS lookup, curated class rules, filtered exports
    ├── mgf-analysis-core/    adduct grammar, precursor statistics, fragment recalibration
    ├── ms/                   formula algebra, adduct ions, sub-formula fragment annotation
    ├── smellfish-core/       natural-product evidence, verdicts, CSV, SPARQL queries
    ├── stats-core/           streaming quantiles, moments, reservoirs, line fits
    ├── bench/                RDKit-oracle parity checks and science ratchets (host-only)
    └── workspace-gates/      repository-wide structure, surface, and ratchet checks
```

Task runner configuration lives in:

```text
├── Makefile.toml            shared cargo-make configuration
├── mk / mk.local / mk.versions standard gate runner and workspace overrides
├── make/                    cargo-make tasks split by concern
├── .config/nextest.toml     nextest profiles
└── .cargo/                  cargo and cargo-mutants configuration
```

## Running apps locally

Serve any of the six apps with the Dioxus CLI:

```bash
./mk web-dev APP=cxsmiles-yoga
```

Valid `APP` values are `cxsmiles-yoga`, `index`, `json-count-rs`,
`lipid-selecto-rs`, `mgf-precursor-erro-rs`, and `smellfish-rs`.

To pass arbitrary arguments directly to `dx`:

```bash
./mk cli ARGS="--help"
```

## Building for production

Production builds pass `--profile wasm-release` (`opt-level = "s"`,
`strip = "debuginfo"` to strip DWARF while keeping `__wasm_bindgen_unstable`).
Pre-parse byte-length and atom-count bounds in `chem-depict` guard third-party
SMILES parsing on `wasm32-unknown-unknown`:

```bash
./mk web-build APP=cxsmiles-yoga      # one app (optional BASE_PATH=/subpath)
./mk web-build-all                    # all six apps
./mk web-size                         # report shipped *_bg-*.wasm byte sizes
```

Outputs are written to `target/dx/<package>/release/web/public/`.

## Quality gate and local checks

Install the verification tools and configure the git hooks once:

```bash
./mk setup
cargo install prek --locked && prek install
```

Run the fast inner check while editing, or the full CI gate before pushing:

```bash
./mk check      # format check, TOML check, typos check, and host clippy
./mk ci-fast    # pre-push subset (skips audit and mutants-diff)
./mk ci         # full CI gate
```

Run `./mk --list` to list the standard `./mk` gates and `local:*` tasks, or
`cargo make --no-workspace --list-all-steps` for every task in `make/*.toml`.

Pure domain crates and UI/upload adapters run unit, integration, and doc tests on
the host (`./mk test`). Because host builds skip `#[cfg(target_arch = "wasm32")]`
code, always run `./mk wasm` (mapped to `lint-wasm`) before pushing WASM changes.

The offline SMARTS generator CLI at
`apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction` is intentionally
excluded from the workspace so native-only bioinformatics dependencies never
enter WASM builds. Run `./mk local:test-evoliposuction` (or invoke `--locked`
directly):

```bash
cargo clippy --manifest-path apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path apps/lipid-selecto-rs/lipidmaps/smarts-evoliposuction/Cargo.toml --locked
```

Run `./mk local:bench-smoke` to run the release benchmark smoke harnesses across
both the workspace crates and `smarts-evoliposuction`.

## Adding a new app

1. Start from an existing app directory such as `apps/index`.
2. Set the package `name` in `Cargo.toml` and `title` in `Dioxus.toml`.
3. Add `"apps/<new-app>"` to `[workspace].members` in the root `Cargo.toml`.
4. Wire the package into `make/lint.toml` (`lint-wasm`), `make/web.toml`
   (`web-build-all`, `web-dev`, `web-build`), and `.github/workflows/deploy.yml`.
5. Ensure the app defines `DocumentHead`, `skip_link`, `id: "main-content"`,
   `crates/ui` components, and EDAM annotations, which are checked by
   `crates/workspace-gates/tests/gate_consistency/`.
6. Run `./mk web-dev APP=<new-app>` and `./mk ci`.

## Continuous integration

Workflows under `.github/workflows/` run through `./mk`:

- **CI (`ci.yml`)**: runs `./mk ci-core` (formatting, TOML check/lint, spelling,
  SPDX headers, shellcheck, commit format, ratchet check, host
  check/clippy/tests/doctests/doc, dependency audit/deny/machete, `msrv`,
  `echoes`, `refquiem`, `semver`, unified `wasm` (`lint-wasm`),
  `local:readme-check`, `local:feature-powerset`), `mutants-diff` shards, links
  all six WASM bundles via `./mk web-build-all` + `./mk web-size`, and checks
  the standalone CLI via `./mk local:test-evoliposuction`.
- **Nightly (`nightly.yml`)**: scheduled daily `./mk ci-nightly-checks`
  (`coverage`, `powerset`, `miri`, `outdated`) plus sharded
  `./mk mutants-affected` (Mon–Sat) or full `./mk mutants` (Sun).
- **Deploy (`deploy.yml`)**: builds all six apps with `BASE_PATH` and deploys to
  GitHub Pages on pushes to `main`.
- **Release (`release.yml`)**: runs `./mk ci-release` on `v*` tags (skips
  crates.io publishing while every crate sets `publish = false`).

## Known limitations

- **WASM UI runtime tests**: host tests exercise pure domain logic (`cxsmiles-core`,
  `mgf`, `lipid-selecto-rs`, `json-count-rs`, `smellfish-rs` SPARQL/CSV/model,
  `upload` streaming, `ui` VirtualDom rendering), whereas browser DOM
  interactions (`web-sys` `Blob`, drag/drop events, live QLever/LIPID MAPS HTTP
  requests, and RDKit.js JS interop) are checked for `wasm32` compilation and
  linting but require browser testing at runtime.
- **Lipid classes outside LMSD are rule-based**: structures found in the
  bundled LMSD index get their recorded class. Others fall back to the curated
  rules in `crates/lipid-core/src/chemical_class/curated.rules` (ADR-0006),
  whose accuracy over LMSD and false-positive rate on ChEMBL decoys are in
  `docs/benchmarks/lipid.md`. Fatty acyls, prenols and sterols are the weakest
  categories there. The genetic-algorithm SMARTS remain only as
  `lipid_core::legacy` for comparison and for custom class lists.
- **smellfish-rs probabilities assume a 1:1 prior**: the natural-product
  probability (ADR-0007) is calibrated on equal numbers of LOTUS natural
  products and `ChEMBL` molecules absent from LOTUS (`docs/benchmarks/np.md`).
  Some of those `ChEMBL` molecules are unrecorded natural products, and a
  collection with another NP fraction needs the prior adjusted
  (`QUESTIONS.md`).
- **CX-SMILES output has refusals and over-generation**: a substituent joined
  to the scaffold by a double or triple bond is refused, and a series with
  several independently moving groups enumerates more structures than it was
  given (ADR-0004, `docs/benchmarks/markush.md`).
- **Evolved SMARTS are scored against other lipids by default**:
  `smarts-evoliposuction` reports held-out MCC over stratified folds, but its
  negatives are other LMSD classes unless `--decoys` is given.
- **Excluded CLI lockfile**: `smarts-evoliposuction` depends on
  `smarts-evolution` (`smiles-rs` 0.1.5) while `smarts-rs` `main` has moved to
  `smiles-rs` 0.2.1; always pass `--locked` rather than regenerating its
  `Cargo.lock`.

## Governance

- Contributing: [`.github/CONTRIBUTING.md`](./.github/CONTRIBUTING.md)
- Security: [`.github/SECURITY.md`](./.github/SECURITY.md)
- Release process:
  [`.github/RELEASE_CHECKLIST.md`](./.github/RELEASE_CHECKLIST.md)
- Architecture: [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md)
- Decisions (ADRs): [`docs/decisions/`](./docs/decisions/0001-standalone-evoliposuction-and-external-contracts.md)
- Open scientific questions: [`QUESTIONS.md`](./QUESTIONS.md)
- Change history: [`CHANGELOG.md`](./CHANGELOG.md)
- License: GNU AGPL v3.0 (`AGPL-3.0-only`)
