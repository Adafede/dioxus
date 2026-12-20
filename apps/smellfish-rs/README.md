# smellfish-rs

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

`smellfish-rs` --- literature-backed NP-likeness scoring.

Scores natural-product-likeness of SMILES structures with a calibrated
probability built on Ertl fragment-contribution scores, checks LOTUS organism
records over QLever/Wikidata SPARQL, and draws structures with RDKit.js.

## Run locally

```bash
dx serve --package smellfish-rs
```

## Build for deployment

```bash
dx build --profile wasm-release --platform web --package smellfish-rs
```

## Tests

```bash
cargo nextest run -p smellfish-core -p smellfish-rs
```

## License

`AGPL-3.0-only` --- see
[`LICENSE`](https://github.com/Adafede/dioxus/blob/main/LICENSE) for details.
