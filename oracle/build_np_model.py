# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Contributors to the dioxus workspace
"""Write apps/smellfish-rs/public/np_model.bin from RDKit's Ertl NP model.

Usage: python -I oracle/build_np_model.py <repo>

The source is `rdkit/Contrib/NP_Score/publicnp.model.gz` of the pinned RDKit
(BSD-3-Clause; model by Ertl, Roggo & Schuffenhauer, J. Chem. Inf. Model.
2008, 48, 68-74). It maps unfolded radius-2 Morgan identifiers to fragment
contributions. The output keeps every identifier unfolded, as sorted
little-endian (u32 identifier, f32 contribution) pairs, so lookups are exact.
Re-running with the pinned RDKit gives no diff.
"""

import gzip
import pickle
import struct
import sys
from pathlib import Path

from rdkit.Contrib import NP_Score


def main() -> None:
    repo = Path(sys.argv[1])
    source = Path(NP_Score.__path__[0]) / "publicnp.model.gz"
    with gzip.open(source) as handle:
        model = pickle.load(handle)  # noqa: S301 - file ships inside the pinned RDKit wheel
    out = bytearray()
    for key in sorted(model):
        if not 0 <= key < 2**32:
            raise SystemExit(f"identifier out of u32 range: {key}")
        out += struct.pack("<If", key, model[key])
    (repo / "apps/smellfish-rs/public/np_model.bin").write_bytes(bytes(out))
    print(f"{len(model)} fragments", file=sys.stderr)


if __name__ == "__main__":
    main()
