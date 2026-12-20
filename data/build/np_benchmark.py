# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Contributors to the dioxus-apps project
"""Draw the labelled set for the NP-probability benchmark.

Usage: python -I data/build/np_benchmark.py <lotus.csv> <chemreps.txt.gz> <out.tsv>

Positives: structures with a Wikidata `found in taxon` statement (the LOTUS
Wikidata SMILES dump), one per first InChIKey block, isomeric SMILES first.
Negatives: ChEMBL structures whose first InChIKey block is not among them.
ChEMBL also holds natural products recorded under no taxon, so some
negatives are mislabelled; docs/benchmarks/np.md states this.
"""

import csv
import gzip
import random
import sys

SEED = 20261220
PER_CLASS = 12000
MAX_SMILES_LEN = 200


def main():
    lotus, chembl, out = sys.argv[1:4]
    best = {}
    with open(lotus, newline="") as fh:
        for row in csv.DictReader(fh):
            key, smiles = row["inchi_key"].strip(), row["smiles"].strip()
            if not key or not smiles or len(smiles) > MAX_SMILES_LEN:
                continue
            rank = (row["smiles_kind"] != "isomeric", row["wikidata_id"], smiles)
            if key[:14] not in best or rank < best[key[:14]][0]:
                best[key[:14]] = (rank, row["wikidata_id"], smiles)
    positives = sorted((qid, smiles) for _, qid, smiles in best.values())
    negatives = []
    with gzip.open(chembl, "rt", newline="") as fh:
        for row in csv.DictReader(fh, delimiter="\t"):
            smiles, key = row["canonical_smiles"].strip(), row["standard_inchi_key"].strip()
            if smiles and key and len(smiles) <= MAX_SMILES_LEN and key[:14] not in best:
                negatives.append((row["chembl_id"], smiles))
    negatives.sort()
    rng = random.Random(SEED)
    with open(out, "w") as fh:
        fh.write("id\tlabel\tsmiles\n")
        for ident, smiles in rng.sample(positives, PER_CLASS):
            fh.write(f"{ident}\t1\t{smiles}\n")
        for ident, smiles in rng.sample(negatives, PER_CLASS):
            fh.write(f"{ident}\t0\t{smiles}\n")


if __name__ == "__main__":
    main()
