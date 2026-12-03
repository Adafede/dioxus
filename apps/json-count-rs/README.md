# json-count-rs

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

`json-count-rs` --- count non-empty JSON leaf values from an uploaded file.

Drag-and-drop (or browse) a JSON file and see a live count of non-empty leaf
values per top-level key (`null`, `""`, `[]`, and `{}` count as `0`), rendered
as a sortable table backed by `json-count-core`. Duplicate keys in a top-level
object accumulate their leaf counts, while duplicate keys inside one array row
object count at most once per row.

## Run locally

```bash
dx serve --package json-count-rs
```

## Build for the website

```bash
dx build --profile wasm-release --platform web --package json-count-rs
```

## License

`AGPL-3.0-only` --- see
[`LICENSE`](https://github.com/Adafede/dioxus/blob/main/LICENSE) for details.
