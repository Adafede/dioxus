# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Contributors to the dioxus-apps project
"""Draw a seeded sample of ChEMBL structures that are not in LMSD.

Usage: python -I data/build/chembl_decoys.py <chemreps.txt.gz> <lmsd.tsv> <out.tsv>
A structure is excluded when its first InChIKey block occurs in LMSD.
"""

import csv
import gzip
import random
import sys

SEED = 20261220
SAMPLE = 5000


def main():
    chembl, lmsd, out = sys.argv[1:4]
    with open(lmsd, newline="") as fh:
        blocks = {r["INCHI_KEY"][:14] for r in csv.DictReader(fh, delimiter="\t") if r["INCHI_KEY"]}
    pool = []
    with gzip.open(chembl, "rt", newline="") as fh:
        for row in csv.DictReader(fh, delimiter="\t"):
            smiles, key = row["canonical_smiles"].strip(), row["standard_inchi_key"].strip()
            if smiles and key and key[:14] not in blocks:
                pool.append((row["chembl_id"], smiles, key))
    pool.sort()
    with open(out, "w") as fh:
        fh.write("chembl_id\tsmiles\tinchikey\n")
        for row in random.Random(SEED).sample(pool, SAMPLE):
            fh.write("\t".join(row) + "\n")


if __name__ == "__main__":
    main()
