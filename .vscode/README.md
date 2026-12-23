# `.vscode/`

Editor configuration for this workspace. It is tracked because it makes the
editor run the same checks as the gate.

`settings.json` and `extensions.json` are strict JSON, not JSONC, so the
reasons for the settings are given here and not in comments.

The rules for what is checked are `rustfmt.toml`, `clippy.toml` and
`.editorconfig`; `settings.json` only makes an editor use them.

## `settings.json`

### rust-analyzer

`cargo.allTargets: true` and `cargo.features: "all"` mirror `./mk lint` so library,
binary, test, and example targets and all features are checked on save.

One target directory for the whole workspace (`cargo.targetDir`), which is also
what the Dioxus CLI uses; a per-crate target directory rebuilds dependencies
twice.

Nextest is the test runner (`cargo.testRunner: "nextest"` with
`NEXTEST_PROFILE: "default"`), so editor test runs use `.config/nextest.toml`
instead of compiling per-crate `cargo test` harnesses. Doctests still run via
`cargo test --doc` (`./mk test`).

`check.command: "clippy"` (with `checkOnSave: true`) matches `./mk lint`, so a
squiggle in the editor and a CI failure report the same finding.

`procMacro.enable: true` and `cargo.buildScripts.enable: true` expand Dioxus
`#[component]`/`rsx!`, `serde`, and `thiserror` macros;
`diagnostics.experimental.enable: true` surfaces experimental `rust-analyzer`
diagnostics in the editor.

### Formatting

rustfmt only for Rust, with the checked-in config. No formatter for TOML on
save: CI compares against `tombi format`. Markdown uses `DavidAnson.vscode-markdownlint`
for general prose; generated crate READMEs are formatted with `panache` and
checked by `./mk local:readme-check`; edit the `//!` docs, not the README.

### Exclusions

The wasm apps' output and the Dioxus CLI's build directory are generated, large,
and in `target/`. Excluded from search and from the file watcher so the editor
does not index a release build.

## `extensions.json`

- **rust-analyzer** is the language server for the whole project.
- **tamasfe.even-better-toml** is a TOML language server. It does not format:
  `tombi` does, in the hooks.
- **DavidAnson.vscode-markdownlint** provides markdown linting and formatting
  for hand-written prose in `.github/` and docs (generated crate READMEs are
  formatted by `panache`).

`typos` is not listed: it is a CLI check, installed by `./mk setup` and run by
`./mk typos` and the git hook.
