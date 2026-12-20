// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Inline JavaScript bridge for `RDKit.js` depiction and the Ertl model bytes, embedded from
//! `assets/rdkit_bridge.js`.

pub(crate) const RDKIT_BRIDGE_JS: &str = include_str!("../assets/rdkit_bridge.js");

#[cfg(test)]
mod tests {
    use super::RDKIT_BRIDGE_JS;

    #[test]
    fn bridge_delegates_np_scoring_to_rust_and_exposes_diagnostics() {
        assert!(
            RDKIT_BRIDGE_JS.contains("getNpModelBytes()"),
            "RDKIT_BRIDGE_JS must expose getNpModelBytes for Rust NpModel"
        );
        assert!(
            RDKIT_BRIDGE_JS.contains("diagnostics()"),
            "RDKIT_BRIDGE_JS must expose diagnostics for asset load checks"
        );
        assert!(
            !RDKIT_BRIDGE_JS.contains("computeNpLikeness"),
            "RDKIT_BRIDGE_JS must not compute duplicate JS binary NP scores"
        );
    }

    #[test]
    fn bridge_only_depicts_and_leaves_matching_to_rust() {
        for removed in [
            "get_qmol",
            "get_substruct_match",
            "MOTIF_LIBRARY",
            "lotus_1percent",
        ] {
            assert!(
                !RDKIT_BRIDGE_JS.contains(removed),
                "RDKIT_BRIDGE_JS must not match structures ({removed}); smellfish_core::motifs does"
            );
        }
        assert!(
            RDKIT_BRIDGE_JS.contains("inspect(smiles, highlightJson)"),
            "inspect must take the Rust highlight JSON"
        );
        assert!(
            RDKIT_BRIDGE_JS.contains("response.ok"),
            "the np_model.bin fetch must check .ok"
        );
    }
}
