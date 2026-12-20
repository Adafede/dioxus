# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Contributors to the dioxus workspace
"""RDKit reference for crates/smellfish-core/src/motifs.rs.

Functional groups come from RDKit's own Contrib/IFG/ifg.py (Ertl 2017). The
label rules (which atoms are core, which degrees are fixed) are restated here
from the Rust module docs, so a disagreement points at either the SMARTS
engine or one of the two restatements.
"""

import re

from rdkit import Chem
from rdkit.Contrib.IFG.ifg import identify_functional_groups

TOKEN = re.compile(r"\[[^\]]*\]|Br|Cl|[BCNOPSFIcnosp]|[()=#-]|[1-9]")
SPECIAL = {
    "Cal": ("[C]", "env", 6, False, 0),
    "Car": ("[c]", "env", 6, True, 0),
    "Oar": ("[o+0]", "core", 8, True, 0),
    "Nar": ("[n+0]", "core", 7, True, 0),
    "Sar": ("[s+0]", "core", 16, True, 0),
    "Oar+": ("[o+]", "core", 8, True, 1),
    "Nar+": ("[n+]", "core", 7, True, 1),
}
Z = {"b": 5, "c": 6, "n": 7, "o": 8, "f": 9, "p": 15, "s": 16, "cl": 17, "br": 35, "i": 53}


def atom_token(tok, substituent):
    if not tok.startswith("["):
        return (f"[{tok}+0]", "core", Z[tok.lower()], tok[0].islower(), 0)
    body = tok[1:-1]
    if body == "R":
        return ("[R]", "anchor", 0, False, 0) if substituent else ("[#6]", "env", 6, False, 0)
    if body in SPECIAL:
        return SPECIAL[body]
    m = re.fullmatch(r"([A-Za-z]+?)(H\d?)?([+-]?)", body)
    symbol, charge = m.group(1), {"": 0, "+": 1, "-": -1}[m.group(3)]
    smarts = f"[{body}+0]" if charge == 0 else f"[{body}]"
    return (smarts, "core", Z[symbol.lower()], symbol[0].islower(), charge)


def compile_label(label, substituent):
    smarts, atoms, bonds = [], [], []
    prev, branches, rings, pending = None, [], {}, "-"
    for tok in TOKEN.findall(label):
        if tok == "(":
            branches.append(prev)
            smarts.append(tok)
        elif tok == ")":
            prev = branches.pop()
            smarts.append(tok)
        elif tok in "=#-":
            pending = tok
            smarts.append(tok)
        elif tok.isdigit():
            if tok in rings:
                other, order = rings.pop(tok)
                bonds.append((other, prev, order if pending == "-" else pending))
            else:
                rings[tok] = (prev, pending)
            pending = "-"
            smarts.append(tok)
        else:
            text, role, z, arom, charge = atom_token(tok, substituent)
            idx = len(atoms)
            if prev is not None:
                bonds.append((prev, idx, pending))
            pending = "-"
            smarts.append(text)
            atoms.append({"role": role, "z": z, "arom": arom, "charge": charge, "deg": 0, "acyl": False})
            prev = idx
    for a, b, order in bonds:
        for x, y in ((a, b), (b, a)):
            atoms[x]["deg"] += 1
            if (
                order == "="
                and atoms[x]["z"] == 6
                and atoms[x]["role"] == "core"
                and atoms[y]["z"] in (8, 16)
                and atoms[y]["role"] == "core"
            ):
                atoms[x]["acyl"] = True
    query = Chem.MolFromSmarts("".join(smarts))
    return {"label": label, "query": query, "atoms": atoms}


def heavy_degree(mol, idx):
    return sum(1 for n in mol.GetAtomWithIdx(idx).GetNeighbors() if n.GetAtomicNum() > 1)


def key(mol, idx):
    a = mol.GetAtomWithIdx(idx)
    return (a.GetAtomicNum(), a.GetIsAromatic(), a.GetFormalCharge())


def signature(mol, atoms):
    return tuple(sorted(key(mol, i) for i in atoms))


def core_signature(pattern):
    return tuple(
        sorted((a["z"], a["arom"], a["charge"]) for a in pattern["atoms"] if a["role"] == "core")
    )


def covers_exactly(mol, pattern, match, members):
    core = sorted(t for a, t in zip(pattern["atoms"], match) if a["role"] == "core")
    if core != sorted(members):
        return False
    for a, t in zip(pattern["atoms"], match):
        fixed = a["role"] == "core" and not a["arom"] and (a["z"] != 6 or a["acyl"])
        if fixed and heavy_degree(mol, t) != a["deg"]:
            return False
    return True


def matches(mol, pattern):
    return mol.GetSubstructMatches(pattern["query"], uniquify=False, maxMatches=1_000_000)


class Library:
    def __init__(self, repo):
        data = repo / "crates/smellfish-core/data"
        labels = set()
        for name in ("ertl_source_vs_synthetic.txt", "ertl_kingdom_enrichment.txt"):
            for line in (data / name).read_text().splitlines():
                line = line.strip()
                if line and not line.startswith("#") and not line.startswith("FG "):
                    labels.add(line.split()[0])
        self.groups = [compile_label(l, False) for l in sorted(labels)]
        self.substituents = [
            compile_label(l.strip(), True)
            for l in (data / "ertl_npsubstituents.txt").read_text().splitlines()
            if l.strip() and not l.startswith("#")
        ]

    def functional_groups(self, mol):
        found = set()
        for fg in identify_functional_groups(mol):
            members = set(fg.atomIds)
            sig = signature(mol, members)
            for pattern in self.groups:
                if core_signature(pattern) != sig:
                    continue
                if any(covers_exactly(mol, pattern, m, members) for m in matches(mol, pattern)):
                    found.add(pattern["label"])
        return sorted(found)

    def substituent_labels(self, mol):
        out = []
        for bond in mol.GetBonds():
            if bond.IsInRing():
                continue
            a, b = bond.GetBeginAtomIdx(), bond.GetEndAtomIdx()
            for anchor, start in ((a, b), (b, a)):
                if not mol.GetAtomWithIdx(anchor).IsInRing():
                    continue
                side, stack = {start}, [start]
                while stack:
                    here = stack.pop()
                    for n in mol.GetAtomWithIdx(here).GetNeighbors():
                        j = n.GetIdx()
                        if j != anchor and n.GetAtomicNum() > 1 and j not in side:
                            side.add(j)
                            stack.append(j)
                sig = signature(mol, side)
                for pattern in self.substituents:
                    if core_signature(pattern) != sig:
                        continue
                    anchor_pos = [i for i, x in enumerate(pattern["atoms"]) if x["role"] == "anchor"]
                    if any(
                        all(m[i] == anchor for i in anchor_pos)
                        and covers_exactly(mol, pattern, m, side)
                        for m in matches(mol, pattern)
                    ):
                        out.append(pattern["label"])
                        break
        return sorted(out)
