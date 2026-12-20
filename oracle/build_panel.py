# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Contributors to the dioxus workspace
"""Assemble the fixed parity panel (oracle/panel.tsv).

Sources, in order:
  * the 204 curated lipid examples in crates/lipid-core/src/examples/*.rs
  * a seeded, category-stratified sample of LMSD (CC BY 4.0, LIPID MAPS)
  * a seeded sample of ChEMBL non-lipid decoys (CC BY-SA 3.0, EMBL-EBI)
  * a few hand-written salts and hydrates, so that NP-likeness parity covers
    the choice of the scored fragment

Usage: python -I oracle/build_panel.py <repo> <lmsd.tsv> <chembl_chemreps.txt.gz>
The output is committed; re-running with the same inputs gives no diff.
"""

import csv
import gzip
import random
import re
import sys
from pathlib import Path

SEED = 20261220
LMSD_PER_CATEGORY = 50
CHEMBL_DECOYS = 300
MAX_SMILES_LEN = 200

FAMILY_CODES = {
    "fatty_acyls": "FA",
    "glycerolipids": "GL",
    "glycerophospholipids": "GP",
    "sphingolipids": "SP",
    "sterol_lipids": "ST",
    "prenol_lipids": "PR",
    "saccharolipids": "SL",
    "polyketides": "PK",
}

SALTS = [
    "O=C([O-])c1ccccc1.[Na+]",
    "CN1CC[C@]23c4c5ccc(O)c4O[C@H]2[C@@H](O)C=C[C@H]3[C@H]1C5.Cl",
    "COc1ccc2nccc([C@@H](O)[C@@H]3C[C@@H]4CCN3C[C@@H]4C=C)c2c1.OS(=O)(=O)O",
    "COc1ccc2cc3[n+](cc2c1OC)CCc1cc2OCOc2cc1-3.[Cl-]",
    "Cn1cnc2c1c(=O)n(C)c(=O)n2C.O",
    "O=C([O-])[C@H](O)[C@@H](O)C(=O)O.[K+]",
    "CN1CCC[C@H]1c1cccnc1.O=C(O)[C@H](O)[C@@H](O)C(=O)O",
    "C[N+](C)(C)CCO.[Cl-]",
    "CN1[C@H]2CC[C@@H]1C[C@H](C2)OC(=O)C(CO)c1ccccc1.CN1[C@H]2CC[C@@H]1C[C@H](C2)OC(=O)C(CO)c1ccccc1.OS(=O)(=O)O",
    "[2H]C([2H])([2H])Oc1ccccc1.[Na+].[Cl-]",
]

PAIR = re.compile(r'\(\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)",?\s*\)', re.S)


def repo_examples(repo):
    rows = []
    for stem, code in FAMILY_CODES.items():
        text = (repo / "crates/lipid-core/src/examples" / f"{stem}.rs").read_text()
        for i, (_, smiles) in enumerate(PAIR.findall(text), start=1):
            smiles = smiles.encode().decode("unicode_escape")
            rows.append((f"EX-{code}-{i:03d}", "example", code, "", smiles))
    return rows


def lmsd_sample(path, rng):
    by_category = {}
    with open(path, newline="") as fh:
        for row in csv.DictReader(fh, delimiter="\t"):
            smiles = row["SMILES"].strip()
            if not smiles or len(smiles) > MAX_SMILES_LEN or "." in smiles:
                continue
            code = row["CATEGORY"].rsplit("[", 1)[-1].rstrip("]")
            main = row["MAIN_CLASS"].rsplit("[", 1)[-1].rstrip("]")
            by_category.setdefault(code, []).append((row["LM_ID"], main, smiles, row["INCHI_KEY"]))
    rows, keys = [], set()
    for code in sorted(by_category):
        pool = sorted(by_category[code])
        for lm_id, main, smiles, key in rng.sample(pool, min(LMSD_PER_CATEGORY, len(pool))):
            rows.append((lm_id, "lmsd", code, main, smiles))
        keys.update(k[3][:14] for k in pool)
    return rows, keys


def chembl_sample(path, rng, lipid_blocks):
    pool = []
    with gzip.open(path, "rt", newline="") as fh:
        for row in csv.DictReader(fh, delimiter="\t"):
            smiles = row["canonical_smiles"].strip()
            key = row["standard_inchi_key"].strip()
            if not smiles or len(smiles) > MAX_SMILES_LEN or "." in smiles:
                continue
            if key[:14] in lipid_blocks:
                continue
            pool.append((row["chembl_id"], smiles))
    pool.sort()
    return [(cid, "chembl", "decoy", "", smi) for cid, smi in rng.sample(pool, CHEMBL_DECOYS)]


def main():
    repo, lmsd, chembl = (Path(a) for a in sys.argv[1:4])
    rng = random.Random(SEED)
    rows = repo_examples(repo)
    lmsd_rows, lipid_blocks = lmsd_sample(lmsd, rng)
    rows += lmsd_rows
    rows += chembl_sample(chembl, rng, lipid_blocks)
    rows += [(f"EX-SALT-{i:03d}", "salt", "salt", "", smi) for i, smi in enumerate(SALTS, 1)]
    out = repo / "oracle" / "panel.tsv"
    with open(out, "w", newline="") as fh:
        fh.write("# Parity panel built by oracle/build_panel.py (seed %d).\n" % SEED)
        fh.write("# LMSD rows: LIPID MAPS Structure Database, CC BY 4.0.\n")
        fh.write("# ChEMBL rows: ChEMBL 37, EMBL-EBI, CC BY-SA 3.0.\n")
        fh.write("id\tsource\tcategory\tmain_class\tsmiles\n")
        for row in rows:
            fh.write("\t".join(row) + "\n")
    print(f"wrote {len(rows)} rows to {out}")


if __name__ == "__main__":
    main()
