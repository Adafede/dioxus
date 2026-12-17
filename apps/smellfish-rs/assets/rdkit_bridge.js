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
function waitForSmellfishMotifs(timeoutMs = 5000) {
  const start = Date.now();
  return new Promise((resolve) => {
    function poll() {
      if (window.__SMELLFISH_MOTIFS) {
        resolve(window.__SMELLFISH_MOTIFS);
        return;
      }
      if (Date.now() - start >= timeoutMs) {
        console.warn("motif-library.js did not initialize before timeout");
        resolve(null);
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
  const motifsObj = await waitForSmellfishMotifs();
  await (motifsObj?.ready ?? Promise.resolve());
  const { MOTIF_LIBRARY, ERTL_SUBSTITUENTS } = motifsObj || {
    MOTIF_LIBRARY: [],
    ERTL_SUBSTITUENTS: [],
  };
  const motifLibraryError = motifsObj
    ? (motifsObj.initError ?? null)
    : "motif-library.js did not initialize before timeout";
  let skippedMotifs = 0;
  let skippedSubstituents = 0;
  let skippedLotusScaffolds = 0;
  let lotusLoadError = null;
  function compilePattern(pattern, kind) {
    try {
      const qmol = RDKit.get_qmol(pattern.smarts);
      if (!qmol) {
        console.warn(`Skipping invalid ${kind} pattern:`, pattern.label || pattern.smarts);
        if (kind === "motif") skippedMotifs++;
        else if (kind === "substituent") skippedSubstituents++;
        return null;
      }
      return { ...pattern, qmol };
    } catch (error) {
      console.warn(`Skipping invalid ${kind} pattern:`, pattern.label || pattern.smarts, error);
      if (kind === "motif") skippedMotifs++;
      else if (kind === "substituent") skippedSubstituents++;
      return null;
    }
  }
  const compiledMotifs = MOTIF_LIBRARY.map((motif) => compilePattern(motif, "motif")).filter(Boolean);
  const compiledSubstituents = ERTL_SUBSTITUENTS.map((sub) => compilePattern(sub, "substituent")).filter(Boolean);

  /* ── LOTUS 1-percent scaffolds (Rutz et al. mortar fragmentation) ──
   * Fetch and compile the pre-filtered scaffold SMILES (MoleculePercentage
   * > 1 %) into RDKit query molecules for substructure searching. */
  let lotusScaffoldQueries = [];
  /* Tiny or acyclic fragments (isopropyl CC(C)C, isopropanol, cyclohexane,
   * THF) occur in most synthetic molecules, so substructure hits on them are
   * not natural-product evidence. Keep only scaffolds with at least one ring
   * and >= 7 heavy atoms; mirrors `is_informative_lotus_scaffold` in
   * crates/smellfish-core/src/evidence/verdict.rs, which re-filters in Rust.
   * Returns `null` when the scaffold cannot be parsed or its descriptors
   * cannot be read, so callers can report it as skipped rather than filtered. */
  function isInformativeLotusScaffold(smiles) {
    let mol = null;
    try {
      mol = RDKit.get_mol(smiles);
      if (!mol) return null;
      const d = JSON.parse(mol.get_descriptors());
      if (!Number.isFinite(d.NumHeavyAtoms) || !Number.isFinite(d.NumRings)) {
        return null;
      }
      return d.NumHeavyAtoms >= 7 && d.NumRings >= 1;
    } catch (_e) {
      return null;
    } finally {
      if (mol && typeof mol.delete === "function") mol.delete();
    }
  }
  try {
    const lotusText = await fetch("lotus_1percent_scaffolds.txt").then((r) => {
      if (!r.ok) {
        throw new Error(`HTTP ${r.status} loading lotus_1percent_scaffolds.txt`);
      }
      return r.text();
    });
    for (const rawLine of lotusText.split(/\r?\n/)) {
      const s = rawLine.trim();
      if (!s || s.startsWith("#")) continue;
      const informative = isInformativeLotusScaffold(s);
      if (informative === null) {
        skippedLotusScaffolds++;
        continue;
      }
      if (!informative) {
        continue;
      }
      try {
        const qmol = RDKit.get_qmol(s);
        if (qmol) {
          lotusScaffoldQueries.push({ smiles: s, qmol });
        } else {
          skippedLotusScaffolds++;
        }
      } catch (_e) {
        skippedLotusScaffolds++;
      }
    }
  } catch (e) {
    lotusLoadError = e?.message || String(e);
    console.warn("lotus_1percent_scaffolds.txt could not be loaded:", e);
  }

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

  function uniqueSorted(values) {
    return [...new Set(values)].sort((a, b) => a - b);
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

  /* RDKit.js supports substructure matching via get_substruct_match. */

  function extractSubstructMatches(mol, qmol) {
    try {
      if (typeof mol.get_substruct_matches === "function") {
        const parsed = safeJsonParse(mol.get_substruct_matches(qmol), null);
        if (Array.isArray(parsed)) {
          return parsed;
        }
      }
      if (typeof mol.get_substruct_match === "function") {
        const match = safeJsonParse(mol.get_substruct_match(qmol), null);
        if (match && (Array.isArray(match.atoms) || Array.isArray(match.bonds))) {
          return [match];
        }
      }
    } catch (_e) {
      return [];
    }
    return [];
  }

  return {
    diagnostics() {
      return {
        motifCount: compiledMotifs.length,
        skippedMotifs,
        substituentCount: compiledSubstituents.length,
        skippedSubstituents,
        lotusScaffoldCount: lotusScaffoldQueries.length,
        skippedLotusScaffolds,
        motifLibraryError,
        lotusLoadError,
        modelLoadError: npModelLoadError,
        modelLoaded: Boolean(npModelBytes && npModelBytes.byteLength > 0),
      };
    },
    getNpModelBytes() {
      return npModelBytes;
    },
    inspect(smiles) {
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

        const hits = [];
        const atoms = [];
        const atomColors = {};
        const atomPriority = {};
        const bonds = [];
        const bondColors = {};
        const bondPriority = {};

        /* Colour palette and priority hierarchy (COL_LOTUS > COL_SCAFF > COL_NP > COL_DECO) */
        const COL_NP    = [0.09, 0.51, 0.18];  /* green   #16a34a */
        const COL_SCAFF = [0.15, 0.37, 0.97];  /* blue    #2563eb */
        const COL_DECO  = [0.56, 0.25, 0.03];  /* amber   #92400e */
        const COL_LOTUS = [0.49, 0.19, 0.86];  /* purple  #7c3aed */

        function classifyMotif(motif) {
          if (motif?.kind === "scaffold") return { colour: COL_SCAFF, priority: 3 };
          if (motif?.source_class === "synthetic") return { colour: COL_DECO, priority: 1 };
          if (motif?.kind === "ring") return { colour: COL_NP, priority: 2 };
          if (motif?.kind === "decoration") {
            return motif?.source_class === "natural"
              ? { colour: COL_NP, priority: 2 }
              : { colour: COL_DECO, priority: 1 };
          }
          const l = String(motif?.label || "").toLowerCase();
          if (l.includes("ring") || l.includes("cycle")) {
            return { colour: COL_NP, priority: 2 };
          }
          return { colour: COL_DECO, priority: 1 };
        }

        function assignHighlight(hitAtoms, hitBonds, colour, priority) {
          for (const atom of hitAtoms) {
            if (priority >= (atomPriority[atom] ?? 0)) {
              atomColors[atom] = colour;
              atomPriority[atom] = priority;
            }
          }
          for (const bond of hitBonds) {
            if (priority >= (bondPriority[bond] ?? 0)) {
              bondColors[bond] = colour;
              bondPriority[bond] = priority;
            }
          }
        }

        function extractMatchedIndices(matches) {
          return {
            hitAtoms: uniqueSorted(
              matches.flatMap((m) => (Array.isArray(m.atoms) ? m.atoms : [])),
            ),
            hitBonds: uniqueSorted(
              matches.flatMap((m) => (Array.isArray(m.bonds) ? m.bonds : [])),
            ),
          };
        }

        for (const motif of compiledMotifs) {
          const matches = extractSubstructMatches(mol, motif.qmol);
          if (!matches.length) continue;
          const { hitAtoms, hitBonds } = extractMatchedIndices(matches);
          if (!hitAtoms.length && !hitBonds.length) {
            continue;
          }
          const { colour, priority } = classifyMotif(motif);
          hits.push({
            label: motif.label,
            kind: motif.kind,
            smarts: motif.smarts,
            source_class: motif.source_class,
            kingdom: motif.kingdom,
            kingdoms: Array.isArray(motif.kingdoms) ? motif.kingdoms : [],
            atoms: hitAtoms,
            bonds: hitBonds,
            colour,
          });
          atoms.push(...hitAtoms);
          bonds.push(...hitBonds);
          assignHighlight(hitAtoms, hitBonds, colour, priority);
        }
        /* LOTUS 1-percent scaffold search (Rutz et al. mortar
         * fragmentation) — substructure match against pre-compiled
         * scaffold query molecules.  Must run *before* SVG rendering
         * so the purple highlights are baked into the SVG. */
        const lotusScaffolds = [];
        for (const scaff of lotusScaffoldQueries) {
          const matches = extractSubstructMatches(mol, scaff.qmol);
          if (!matches.length) continue;
          const { hitAtoms, hitBonds } = extractMatchedIndices(matches);
          if (hitAtoms.length || hitBonds.length) {
            lotusScaffolds.push(scaff.smiles);
            atoms.push(...hitAtoms);
            bonds.push(...hitBonds);
            assignHighlight(hitAtoms, hitBonds, COL_LOTUS, 4);
          }
        }
        /*
         * RDKit.js supports per-atom and per-bond highlight colours
         * via highlightAtomColors and highlightBondColors options.
         */
        let svg;
        if (atoms.length || bonds.length) {
          const details = {
            atoms: uniqueSorted(atoms),
            bonds: uniqueSorted(bonds),
            highlightAtomColors: atomColors,
            highlightBondColors: bondColors,
            continuousHighlight: true,
            atomHighlightsAreCircles: true,
            addAtomIndices: false,
          };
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

        // Check Ertl's top-2000 most common natural-product substituents
        const matchedSubstituents = [];
        for (const sub of compiledSubstituents) {
          const matches = extractSubstructMatches(mol, sub.qmol);
          for (const match of matches) {
            const hitAtoms = Array.isArray(match.atoms) ? match.atoms : [];
            const hitBonds = Array.isArray(match.bonds) ? match.bonds : [];
            if (hitAtoms.length || hitBonds.length) {
              matchedSubstituents.push(sub.label);
            }
          }
        }

        return {
          canonicalsmiles,
          isomericsmiles,
          inchikey,
          svg,
          motifs: hits,
          lotus_scaffolds: lotusScaffolds,
          descriptors,
          stereo_tags: stereoTags,
          num_atoms: numAtoms,
          substituents: matchedSubstituents,
        };
      });
    },
  };
})();

window.__smilesRdkit = {
  ready: rdkitReady,
  async inspect(smiles) {
    const bridge = await rdkitReady;
    return bridge.inspect(smiles);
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
