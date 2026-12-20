#!/usr/bin/env bash
# Install every tool the other tasks call, at a pinned version.
#
# `cargo binstall` is used where it is available because compiling these from
# source is minutes each and they are prebuilt binaries. It is not a
# requirement: `cargo install --locked --version` produces the same binary, just
# slower, so a contributor without binstall gets the same set, later.
#
# Versions are pinned rather than floating. A tool that changes its output
# between releases changes what a task prints, and a task whose output is
# asserted on -- `readme-check` and the JUnit report both are -- becomes a task
# whose failure is a version bump rather than a defect.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

# The toolchain itself, from rust-toolchain.toml. rustup reads that file, so
# this is one line and it cannot disagree with the pin.
echo "==> toolchain"
rustup show active-toolchain >/dev/null || rustup toolchain install

have_binstall=false
if command -v cargo-binstall >/dev/null 2>&1; then
  have_binstall=true
fi

# Named `install_tool`, not `install`, so it does not shadow coreutils `install`.
install_tool() {
  local crate="$1" version="$2"
  local spec="$crate@$version"
  echo "==> $spec"
  if $have_binstall; then
    # `--no-confirm` because this is a script, and a prompt nobody is there to
    # answer is a hang rather than a question.
    if cargo binstall --no-confirm "$spec"; then
      return
    fi
    echo "    binstall could not provide $spec; falling back to cargo install" >&2
  fi
  cargo install --locked "$crate" --version "$version"
}

# Test runner and task runner. Without these every other task that mentions
# tests, or that is a task at all, is wrong.

# Lints and manifest hygiene.
install_tool cargo-edit 0.13.13   # `cargo upgrade`, `cargo add`, `cargo rm`
install_tool cargo-msrv 0.19.3    # the real MSRV, rather than the asserted one

# Supply chain (run manually via `./mk udeps` and `./mk local:unsafe`).
# `make/scripts/unsafe-audit.sh` needs nothing installed; `cargo-geiger` 0.13.0
# cannot parse this workspace's manifests.
install_tool cargo-udeps 0.1.61

# `cargo-readme` (>= 3.4.x; pinned in mk.local) and `panache` (installed via
# `./mk setup`'s `install-panache` task) regenerate crate READMEs.
# Gate tools (including `tombi`) are installed and checked via `./mk setup`.

DX_VERSION=$(awk '/^name = "dioxus"$/ { found = 1; next } found && /^version = / { gsub(/"/, "", $3); print $3; exit }' Cargo.lock)
: "${DX_VERSION:?could not read the resolved dioxus version from Cargo.lock}"
echo "==> dioxus-cli@$DX_VERSION"
if ! command -v dx >/dev/null 2>&1 || [ "$(dx --version 2>/dev/null | awk '{print $2}')" != "$DX_VERSION" ]; then
  cargo install dioxus-cli --version "$DX_VERSION" --locked
else
  echo "    dx is already $DX_VERSION"
fi

echo
echo "Installed. The tasks are:"
echo
./mk --list-all-steps
