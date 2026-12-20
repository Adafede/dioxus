#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Contributors to the dioxus-apps project
#
# Download every dataset in data/manifest.toml into target/bench-data/ and
# verify its SHA-256, then derive the TSV tables the panel builder and the
# `bench lipid` and `bench np` benchmarks read.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$root/target/bench-data"
mkdir -p "$out"

value() { # value <section> <key>
    awk -v s="[$1]" -v k="$2" '
        $0 == s { in_s = 1; next }
        /^\[/ { in_s = 0 }
        in_s && $1 == k { sub(/^[^=]*= *"/, ""); sub(/"$/, ""); print; exit }
    ' "$root/data/manifest.toml"
}

for section in lmsd chembl lotus; do
    file="$(value "$section" file)"
    url="$(value "$section" url)"
    want="$(value "$section" sha256)"
    if [ ! -f "$out/$file" ]; then
        echo "fetching $section from $url"
        mkdir -p "$(dirname "$out/$file")"
        curl -fsSL --retry 3 -o "$out/$file.part" "$url"
        mv "$out/$file.part" "$out/$file"
    fi
    got="$(sha256sum "$out/$file" | cut -d' ' -f1)"
    if [ "$got" != "$want" ]; then
        echo "$file: sha256 $got does not match the manifest ($want)" >&2
        exit 1
    fi
done

if [ ! -f "$out/lmsd.tsv" ]; then
    (cd "$out" && unzip -o -q lmsd.sdf.zip && python3 -I "$root/data/build/lmsd_to_tsv.py" structures.sdf lmsd.tsv)
fi
if [ ! -f "$out/chembl_decoys.tsv" ]; then
    python3 -I "$root/data/build/chembl_decoys.py" "$out/chembl_37_chemreps.txt.gz" "$out/lmsd.tsv" "$out/chembl_decoys.tsv"
fi
if [ ! -f "$out/lotus/lotus-wikidata-smiles.csv" ]; then
    tar -xzf "$out/$(value lotus file)" -C "$out/lotus" lotus-wikidata-smiles.csv
fi
if [ ! -f "$out/np_benchmark.tsv" ]; then
    python3 -I "$root/data/build/np_benchmark.py" "$out/lotus/lotus-wikidata-smiles.csv" "$out/chembl_37_chemreps.txt.gz" "$out/np_benchmark.tsv"
fi
echo "datasets ready in $out"
