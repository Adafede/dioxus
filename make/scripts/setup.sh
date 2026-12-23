#!/usr/bin/env bash
# Installs the optional development tools at pinned versions, with
# `cargo binstall` when it is available and `cargo install --locked` otherwise.
# Gate tools are installed by `./mk setup`.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

echo "==> toolchain"
rustup show active-toolchain >/dev/null || rustup toolchain install

have_binstall=false
if command -v cargo-binstall >/dev/null 2>&1; then
  have_binstall=true
fi

# Not `install`, which would shadow coreutils.
install_tool() {
  local crate="$1" version="$2"
  local spec="$crate@$version"
  echo "==> $spec"
  if $have_binstall; then
    if cargo binstall --no-confirm "$spec"; then
      return
    fi
    echo "    binstall could not provide $spec; falling back to cargo install" >&2
  fi
  cargo install --locked "$crate" --version "$version"
}

install_tool cargo-edit 0.13.13   # `cargo upgrade`, `cargo add`, `cargo rm`
install_tool cargo-msrv 0.19.3    # the real MSRV, rather than the asserted one

install_tool cargo-udeps 0.1.61

# `dx` must match the `dioxus` version in `Cargo.lock`.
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
