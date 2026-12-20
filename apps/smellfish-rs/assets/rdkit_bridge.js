function waitForInitRDKitModule(timeoutMs = 12000) {
  const start = Date.now();
  return new Promise((resolve, reject) => {
    function poll() {
      if (typeof initRDKitModule === "function") {
        resolve(initRDKitModule);
        return;
      }
      if (Date.now() - start >= timeoutMs) {
        reject(new Error("RDKit_minimal.js is not loaded"));
        return;
      }
      setTimeout(poll, 16);
    }
    poll();
  });
}
function numericField(descriptors, names) {
  for (const name of names) {
    const value = descriptors?.[name];
    if (typeof value === "number" && Number.isFinite(value)) {
      return value;
    }
    if (typeof value === "string" && value.trim() !== "") {
      const parsed = Number(value);
      if (Number.isFinite(parsed)) {
        return parsed;
      }
    }
  }
  return null;
}

/*
 * Ertl natural-product-likeness model bytes loader.
 *
 * Raw bytes of `np_model.bin` are passed directly to Rust (`smellfish_core::np_score::NpModel`),
 * which computes unfolded radius-2 Morgan scores in pure Rust.
 */
const CANONICAL_SMILES_OPTS = JSON.stringify({
  canonical: true,
  isomericSmiles: false,
});
const ISOMERIC_SMILES_OPTS = JSON.stringify({
  canonical: true,
  isomericSmiles: true,
});
let npModelBytes = null; /* Uint8Array */
let npModelLoadError = null;

async function loadNpModel() {
  try {
    const response = await fetch("np_model.bin");
    if (!response.ok) {
      throw new Error(`HTTP ${response.status} loading np_model.bin`);
    }
    const buffer = await response.arrayBuffer();
    if (buffer.byteLength === 0 || buffer.byteLength % 8 !== 0) {
      throw new Error(`Invalid np_model.bin byteLength: ${buffer.byteLength}`);
    }
    npModelBytes = new Uint8Array(buffer);
    npModelLoadError = null;
  } catch (e) {
    const msg = e?.message || String(e);
    npModelLoadError = msg;
    console.error("np_model.bin could not be loaded:", e);
    npModelBytes = null;
  }
}

const rdkitReady = (async () => {
  const [init, _modelLoaded] = await Promise.all([
    waitForInitRDKitModule(),
    loadNpModel(),
  ]);
  const RDKit = await init();

  function withMol(smiles, callback) {
    const trimmed = String(smiles || "").trim();
    if (!trimmed) {
      return { error: "smiles is required" };
    }
    let mol = null;
    try {
      mol = RDKit.get_mol(trimmed);
    } catch (_error) {
      return { error: "rdkit.js could not parse the structure" };
    }
    if (!mol) {
      return { error: "rdkit.js could not parse the structure" };
    }
    try {
      return callback(mol);
    } finally {
      if (typeof mol.delete === "function") {
        mol.delete();
      }
    }
  }

  function safeJsonParse(raw, fallback) {
    if (!raw) return fallback;
    try {
      const parsed = JSON.parse(raw);
      return parsed ?? fallback;
    } catch (_e) {
      return fallback;
    }
  }

  /*
   * Motif matching runs in Rust (smellfish_core::motifs), which sends atom
   * colours keyed by atom index plus the element of every atom. The indices
   * are used only if RDKit numbered the same atoms the same way; otherwise
   * the structure is drawn without highlights rather than with wrong ones.
   * Bonds arrive as atom pairs and are mapped to RDKit bond indices here.
   */
  function highlightDetails(mol, highlight) {
    if (!highlight || !Array.isArray(highlight.atoms) || !highlight.atoms.length) {
      return null;
    }
    const molecule = safeJsonParse(mol.get_json(), null)?.molecules?.[0];
    const atoms = molecule?.atoms;
    const elements = highlight.elements;
    if (!Array.isArray(atoms) || !Array.isArray(elements) || atoms.length !== elements.length) {
      return null;
    }
    for (let i = 0; i < atoms.length; i++) {
      if ((atoms[i]?.z ?? 6) !== elements[i]) {
        return null;
      }
    }
    const bondIndex = new Map();
    (molecule.bonds || []).forEach((bond, index) => {
      const [a, b] = bond.atoms || [];
      bondIndex.set(`${Math.min(a, b)}-${Math.max(a, b)}`, index);
    });
    const atomColors = {};
    for (const { atom, colour } of highlight.atoms) {
      atomColors[atom] = colour;
    }
    const bondColors = {};
    for (const { atoms: pair, colour } of highlight.bonds || []) {
      const index = bondIndex.get(`${pair[0]}-${pair[1]}`);
      if (index !== undefined) {
        bondColors[index] = colour;
      }
    }
    return {
      atoms: Object.keys(atomColors).map(Number),
      bonds: Object.keys(bondColors).map(Number),
      highlightAtomColors: atomColors,
      highlightBondColors: bondColors,
      continuousHighlight: true,
      atomHighlightsAreCircles: true,
      addAtomIndices: false,
    };
  }

  return {
    diagnostics() {
      return {
        modelLoadError: npModelLoadError,
        modelLoaded: Boolean(npModelBytes && npModelBytes.byteLength > 0),
      };
    },
    getNpModelBytes() {
      return npModelBytes;
    },
    inspect(smiles, highlightJson) {
      return withMol(smiles, (mol) => {
        const canonicalsmiles = mol.get_smiles(CANONICAL_SMILES_OPTS);
        const isomericsmiles = mol.get_smiles(ISOMERIC_SMILES_OPTS);
        const inchi = mol.get_inchi();
        if (!inchi) {
          throw new Error("rdkit.js could not generate InChI");
        }
        const inchikey = RDKit.get_inchikey_for_inchi(inchi);
        if (!inchikey) {
          throw new Error("rdkit.js could not generate InChIKey");
        }
        const rawDescriptors = safeJsonParse(mol.get_descriptors(), {});
        const parsedStereo = safeJsonParse(mol.get_stereo_tags(), {});
        const stereoTags = Array.isArray(parsedStereo)
          ? parsedStereo.map((t) => (Array.isArray(t) ? t.join(":") : String(t)))
          : [
              ...(Array.isArray(parsedStereo?.CIP_atoms)
                ? parsedStereo.CIP_atoms.map((t) =>
                    Array.isArray(t) ? t.join(":") : String(t),
                  )
                : []),
              ...(Array.isArray(parsedStereo?.CIP_bonds)
                ? parsedStereo.CIP_bonds.map((t) =>
                    Array.isArray(t) ? t.join(":") : String(t),
                  )
                : []),
            ];
        const heavyAtoms = numericField(rawDescriptors, [
          "NumHeavyAtoms",
          "num_heavy_atoms",
          "numHeavyAtoms",
        ]);
        const descriptors = {
          amw: numericField(rawDescriptors, ["amw", "AMW"]),
          exact_mw: numericField(rawDescriptors, [
            "exactmw",
            "exact_mw",
            "ExactMolWt",
            "exact_molecular_weight",
          ]),
          clogp: numericField(rawDescriptors, ["CrippenClogP", "MolLogP", "clogp"]),
          tpsa: numericField(rawDescriptors, ["tpsa", "TPSA"]),
          fraction_csp3: numericField(rawDescriptors, ["fractionCSP3", "FractionCSP3"]),
          ring_count: numericField(rawDescriptors, ["NumRings", "num_rings"]),
          aromatic_ring_count: numericField(rawDescriptors, [
            "NumAromaticRings",
            "num_aromatic_rings",
          ]),
          aliphatic_ring_count: numericField(rawDescriptors, [
            "NumAliphaticRings",
            "num_aliphatic_rings",
          ]),
          rotatable_bonds: numericField(rawDescriptors, [
            "NumRotatableBonds",
            "num_rotatable_bonds",
          ]),
          hba: numericField(rawDescriptors, ["NumHAcceptors", "lipinskiHBA", "hba"]),
          hbd: numericField(rawDescriptors, ["NumHDonors", "lipinskiHBD", "hbd"]),
          hetero_atoms: numericField(rawDescriptors, [
            "NumHeteroatoms",
            "num_heteroatoms",
            "heteroatoms",
          ]),
        };

        let svg;
        const details = highlightDetails(mol, safeJsonParse(highlightJson, null));
        if (details) {
          try {
            svg = mol.get_svg_with_highlights(JSON.stringify(details));
          } catch (_e) {
            svg = mol.get_svg();
          }
        } else {
          svg = mol.get_svg();
        }

        let numAtoms =
          typeof heavyAtoms === "number" && Number.isFinite(heavyAtoms) && heavyAtoms > 0
            ? heavyAtoms
            : 0;
        if (numAtoms === 0 && typeof mol.get_num_atoms === "function") {
          numAtoms = mol.get_num_atoms();
        }

        return {
          canonicalsmiles,
          isomericsmiles,
          inchikey,
          svg,
          descriptors,
          stereo_tags: stereoTags,
          num_atoms: numAtoms,
        };
      });
    },
  };
})();

window.__smilesRdkit = {
  ready: rdkitReady,
  async inspect(smiles, highlightJson) {
    const bridge = await rdkitReady;
    return bridge.inspect(smiles, highlightJson);
  },
  async diagnostics() {
    const bridge = await rdkitReady;
    return bridge.diagnostics();
  },
  async getNpModelBytes() {
    const bridge = await rdkitReady;
    return bridge.getNpModelBytes();
  },
};
