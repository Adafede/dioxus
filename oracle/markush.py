# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Contributors to the dioxus workspace
"""Read the CX-SMILES cxsmiles-core emitted with RDKit and enumerate it.

Usage: python -I oracle/markush.py <repo>

Reads oracle/markush_series.tsv and crates/bench/golden/markush_emitted.tsv
(written by `bench markush`), and writes crates/bench/golden/markush_rdkit.tsv:
series id, whether RDKit parsed the CX-SMILES ("-" when cxsmiles-core refused
the series with an error), the canonical SMILES of the inputs and of the
MolEnumerator enumeration (space separated).
"""

import sys
from pathlib import Path

from rdkit import Chem, RDLogger, rdBase
from rdkit.Chem import rdMolEnumerator

RDLogger.DisableLog("rdApp.*")

MAX_ENUMERATED = 500


def rows(path):
    for line in path.read_text().splitlines():
        if line and not line.startswith("#") and not line.startswith("id\t"):
            yield line.split("\t")


def canonical(smiles):
    mol = Chem.MolFromSmiles(smiles)
    return Chem.MolToSmiles(mol) if mol is not None else None


def enumerate_cx(cx):
    mol = Chem.MolFromSmiles(cx)
    if mol is None:
        return False, set()
    try:
        bundle = rdMolEnumerator.Enumerate(mol, MAX_ENUMERATED)
    except (RuntimeError, ValueError) as err:
        print(f"RDKit cannot enumerate {cx}: {err}", file=sys.stderr)
        return True, set()
    if len(bundle) == 0:
        return True, {Chem.MolToSmiles(mol)}
    out = set()
    for m in bundle:
        try:
            Chem.SanitizeMol(m)
            out.add(Chem.MolToSmiles(m))
        except Exception:  # noqa: BLE001 - an unsanitizable product is not an input
            out.add("!" + Chem.MolToSmiles(m, canonical=True))
    return True, out


def main(repo):
    series = {r[0]: r[1].split() for r in rows(repo / "oracle/markush_series.tsv")}
    out = [
        f"# RDKit {rdBase.rdkitVersion} reading of markush_emitted.tsv; written by oracle/markush.py.",
        "id\tparsed\tinputs\tenumerated",
    ]
    for ident, construct, cx in rows(repo / "crates/bench/golden/markush_emitted.tsv"):
        inputs = sorted({c for c in map(canonical, series[ident]) if c})
        if construct == "Error":
            out.append(f"{ident}\t-\t{' '.join(inputs)}\t")
            continue
        parsed, enumerated = enumerate_cx(cx)
        out.append(
            f"{ident}\t{int(parsed)}\t{' '.join(inputs)}\t{' '.join(sorted(enumerated))}"
        )
    (repo / "crates/bench/golden/markush_rdkit.tsv").write_text("\n".join(out) + "\n")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
