#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Contributors to the dioxus-apps project
#
# Counts the `unsafe` tokens in every crate of the dependency tree, as
# `cargo geiger` did. cargo-geiger 0.13.0 cannot parse a multi-line inline table
# (TOML 1.0), which one git dependency uses, so this script uses `cargo`, `grep`,
# `sed`, `awk` and `find` only. Crate paths come from the `manifest_path` fields
# of `cargo metadata`, direct dependencies from `cargo tree --depth 1`.
#
# Advisory: the exit status is success. `unsafe_code = "forbid"` gates the
# workspace's own code.
set -euo pipefail
cd "$(dirname "$0")/../.."

root=$(pwd)

# ── the crate list, and which of them are ours ──────────────────────────────

# Prints `name|version` from a manifest's `[package]`. The version is empty when
# inherited from the workspace; `|` keeps that empty field, which a tab
# separator would collapse.
read_crate() {
    awk '
        function unq(s) { sub(/^"/, "", s); sub(/".*$/, "", s); return s }
        BEGIN { in_pkg = 0; name = ""; ver = "" }
        /^\[/ { in_pkg = ($0 ~ /^\[package\]/); next }
        in_pkg && /^[ \t]*name[ \t]*=/ {
            v = $0; sub(/^[^=]*=[ \t]*/, "", v)
            if (v ~ /^"/) { name = unq(v) }
        }
        in_pkg && /^[ \t]*version[ \t]*=/ {
            v = $0; sub(/^[^=]*=[ \t]*/, "", v)
            if (v ~ /workspace/) { ver = "" }
            else if (v ~ /^"/) { ver = unq(v) }
        }
        in_pkg && /^[ \t]*version\.workspace[ \t]*=/ { ver = "" }
        END { print name "|" ver }
    ' "$1"
}

# `head -1`: `exit` inside awk still runs `END`.
workspace_version=$(awk '
    /^\[workspace.package\]/ { in_ws = 1; next }
    /^\[/ { in_ws = 0 }
    in_ws && /^[ \t]*version[ \t]*=/ {
        v = $0; sub(/^[^=]*=[ \t]*/, "", v); gsub(/"/, "", v)
        print v; exit
    }
' Cargo.toml | head -1)
: "${workspace_version:?could not read the workspace version from Cargo.toml}"

# Each manifest once: two package ids can share one git checkout.
crate_roots=$(
    cargo metadata --format-version 1 --locked 2>/dev/null \
        | grep -o '"manifest_path":"[^"]*"' \
        | sed 's/^"manifest_path":"//; s/"$//' \
        | grep '/Cargo\.toml$' \
        | sort -u
)
if [ -z "$crate_roots" ]; then
    echo "cargo metadata reported no packages; is Cargo.lock up to date?" >&2
    exit 1
fi

direct_names=$(
    cargo tree --edges normal --prefix none --depth 1 --all-features 2>/dev/null \
        | awk '{ print $1 }' | sort -u
)

# ── the scan ────────────────────────────────────────────────────────────────

rows=$(mktemp)
trap 'rm -f "$rows"' EXIT

printf '%7s  %7s  %-10s  %s\n' 'unsafe' 'files' 'kind' 'crate'

total_uses=0
crates_with_unsafe=0
crates_forbidding=0

while IFS= read -r root_of_crate; do
    [ -n "$root_of_crate" ] || continue
    IFS='|' read -r name version < <(read_crate "$root_of_crate")
    [ -n "$name" ] || continue
    if [ -z "$version" ]; then version=$workspace_version; fi

    case $root_of_crate in
        "$root"/*) kind=workspace ;;
        *)
            if grep -qxF -- "$name" <<<"$direct_names"; then
                kind=direct
            else
                kind=transitive
            fi
            ;;
    esac

    crate_dir=$(dirname "$root_of_crate")

    # A member's `target/` may sit beside its sources.
    scan=(--include='*.rs' --exclude-dir=target --exclude-dir=.git -r)

    # `grep` exits 1 on no match.
    uses=$(grep -o "${scan[@]}" -E '\bunsafe\b' -- "$crate_dir" 2>/dev/null | wc -l) || true
    files=$(find "$crate_dir" -type f -name '*.rs' \
        -not -path '*/target/*' -not -path '*/.git/*' -print 2>/dev/null | wc -l) || true

    forbid=""
    if grep -q "${scan[@]}" -E '#![[:space:]]*\[[[:space:]]*forbid[[:space:]]*\([[:space:]]*unsafe_code[[:space:]]*\)' \
        -- "$crate_dir" 2>/dev/null; then
        forbid="  #![forbid(unsafe_code)]"
        crates_forbidding=$((crates_forbidding + 1))
    fi

    printf '%d\t%d\t%s\t%s %s%s\n' \
        "$uses" "$files" "$kind" "$name" "$version" "$forbid" >>"$rows"

    total_uses=$((total_uses + uses))
    if [ "$uses" -gt 0 ]; then crates_with_unsafe=$((crates_with_unsafe + 1)); fi
done < <(printf '%s\n' "$crate_roots")

# Most unsafe first, then by name.
sort -t$'\t' -k1,1nr -k4,4 "$rows" | awk -F'\t' '
    { printf "%7s  %7s  %-10s  %s\n", $1, $2, $3, $4 }
'

crates_scanned=$(wc -l <"$rows" | tr -d ' ')
printf '\n%s crates scanned, %d using unsafe, %d declaring #[forbid(unsafe_code)], %d uses in total\n' \
    "$crates_scanned" "$crates_with_unsafe" "$crates_forbidding" "$total_uses"
