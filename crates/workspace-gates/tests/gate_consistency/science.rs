// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

// The `science` gates: the RDKit-parity ratchets and their provenance.
//
// `crates/bench` measures the rates and enforces the floors; this module only
// checks that the floors exist, are well formed and have not been lowered
// below the values committed here, the same shape as the coverage ratchet in
// `surfaces.rs`.
use super::*;

/// Lowest accepted floor per metric. Raise these when `mk.local` goes up.
const SCIENCE_MINIMUMS: &[(&str, u32)] = &[
    ("PARSE", 1000),
    ("MORGAN", 1000),
    ("MASS", 1000),
    ("KEY_ISOMERIC", 969),
    ("KEY_CONNECTIVITY", 1000),
    ("NP_DISTINCT", 1000),
    ("NP_COUNT_WEIGHTED", 1),
    ("LMSD_SMARTS", 856),
    ("MOTIF_GROUPS", 1000),
    ("MOTIF_SUBSTITUENTS", 1000),
    ("LIPID_RULES_MAIN", 822),
    ("LIPID_RULES_DECOY_CLEAN", 940),
    ("LIPID_LOOKUP_MAIN", 1000),
    ("NP_AUC", 974),
    ("NP_BRIER_SKILL", 762),
    ("CXSMILES_PARSE", 1000),
    ("CXSMILES_RECALL", 916),
    ("CXSMILES_PRECISION", 927),
];

fn science_floor(mk_local: &str, name: &str) -> Option<u32> {
    let key = format!("SCIENCE_FLOOR_{name}_PERMILLE=\"");
    mk_local.lines().find_map(|line| {
        line.trim()
            .strip_prefix(&key)
            .and_then(|rest| rest.strip_suffix('"'))
            .and_then(|value| value.parse().ok())
    })
}

#[test]
fn science_floors_exist_and_never_drop_below_their_minimums() -> Result<()> {
    let mk_local = read("mk.local")?;
    for &(name, minimum) in SCIENCE_MINIMUMS {
        let floor = science_floor(&mk_local, name)
            .ok_or_else(|| format!("SCIENCE_FLOOR_{name}_PERMILLE missing or malformed"))?;
        assert!(
            floor <= 1000,
            "SCIENCE_FLOOR_{name}_PERMILLE is per mille: {floor}"
        );
        assert!(
            floor >= minimum,
            "SCIENCE_FLOOR_{name}_PERMILLE regressed below {minimum}: {floor}"
        );
    }
    Ok(())
}

#[test]
fn oracle_panel_and_goldens_carry_their_provenance() -> Result<()> {
    let panel = read("oracle/panel.tsv")?;
    for licence in ["CC BY 4.0", "CC BY-SA 3.0"] {
        assert!(
            panel.contains(licence),
            "oracle/panel.tsv lost its {licence} notice"
        );
    }
    let requirements = read("oracle/requirements.txt")?;
    let pinned = requirements
        .lines()
        .find_map(|l| l.strip_prefix("rdkit=="))
        .ok_or("oracle/requirements.txt must pin rdkit with ==")?;
    for golden in ["molecules.tsv", "morgan.tsv", "lmsd_smarts.tsv"] {
        let text = read(&format!("crates/bench/golden/{golden}"))?;
        assert!(
            text.starts_with(&format!("# RDKit {pinned};")),
            "{golden} was not generated with the pinned RDKit {pinned}"
        );
    }
    let manifest = read("data/manifest.toml")?;
    for source in ["lmsd", "chembl"] {
        assert!(
            manifest.contains(&format!("[{source}]")),
            "data/manifest.toml lacks the [{source}] entry the panel was drawn from"
        );
    }
    Ok(())
}
