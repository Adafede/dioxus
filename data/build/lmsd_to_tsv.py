# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Contributors to the dioxus-apps project
"""Flatten the LMSD SDF into a TSV of the fields the panel and indexes use.

Usage: python -I data/build/lmsd_to_tsv.py <structures.sdf> <lmsd.tsv>
"""

import sys

FIELDS = [
    "LM_ID", "CATEGORY", "MAIN_CLASS", "SUB_CLASS", "CLASS_LEVEL4", "INCHI_KEY",
    "SMILES", "FORMULA", "EXACT_MASS", "NAME", "ABBREVIATION",
]


def main():
    source, target = sys.argv[1:3]
    with open(target, "w") as out, open(source, encoding="utf-8", errors="replace") as sdf:
        out.write("\t".join(FIELDS) + "\n")
        record, key = {}, None
        for line in sdf:
            line = line.rstrip("\n")
            if line.startswith("$$$$"):
                out.write("\t".join(record.get(f, "").replace("\t", " ") for f in FIELDS) + "\n")
                record, key = {}, None
            elif line.startswith("> <"):
                key = line[3 : line.index(">", 3)]
            elif key is not None:
                if line == "":
                    key = None
                elif key not in record:
                    record[key] = line


if __name__ == "__main__":
    main()
