// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Validation tests for Top-4 DDA CV resonance, empty-MS2 reservoir protection, and charged SMILES.

use mgf::{MgfBlock, MgfHeader, MgfPeak};

use crate::{FragmentPoint, LineIngestor, cross_validated_fragment_fit, fragment_points};

#[test]
fn top4_dda_resonance_falls_back_to_rank_stratified_cv() -> Result<(), String> {
    let mut points = Vec::new();
    // Simulate Top-4 DDA: MS1 sits at indices divisible by 5, MS2 at 1..4, 6..9, ...
    for cycle in 0..10_usize {
        for slot in 1..=4_usize {
            let spectrum = cycle * 5 + slot;
            for mz in [110.0_f64, 200.0, 350.0, 500.0] {
                let ppm = 0.01_f64.mul_add(mz, 2.0);
                points.push(FragmentPoint { spectrum, mz, ppm });
            }
        }
    }
    let fit = cross_validated_fragment_fit(&points, 5)
        .ok_or("Top-4 DDA schedule must not fail CV due to modulo-5 fold resonance")?;
    assert!(
        (fit.fit.slope - 0.01).abs() < 1e-6,
        "slope mismatch: got={} want=0.01",
        fit.fit.slope
    );
    assert!(
        (fit.fit.intercept - 2.0).abs() < 1e-4,
        "intercept mismatch: got={} want=2.0",
        fit.fit.intercept
    );
    Ok(())
}

#[test]
fn empty_ms2_spectra_do_not_evict_populated_reservoir_entries() {
    let mut ingestor = LineIngestor::new();
    // Push 3,000 empty-peak spectra first, then 100 valid caffeine spectra.
    for i in 0..3_000_usize {
        ingestor.feed_block(&MgfBlock {
            index: i + 1,
            header: MgfHeader {
                formula: Some("C8H10N4O2".to_string()),
                adduct: Some("[M+H]+".to_string()),
                latest_precursor_mz: Some(195.087_652),
                ..MgfHeader::default()
            },
            peaks: Vec::new(),
            terminated: true,
        });
    }
    for i in 0..100_usize {
        ingestor.feed_block(&MgfBlock {
            index: 3_001 + i,
            header: MgfHeader {
                formula: Some("C8H10N4O2".to_string()),
                adduct: Some("[M+H]+".to_string()),
                latest_precursor_mz: Some(195.087_652),
                ..MgfHeader::default()
            },
            peaks: vec![MgfPeak {
                mz: 138.066_190,
                intensity: Some(100.0),
            }],
            terminated: true,
        });
    }
    let stats = ingestor.finish();
    assert_eq!(
        stats.fragment_spectra, 100,
        "empty MS2 spectra must not consume or evict reservoir slots"
    );
    assert_eq!(
        stats.fragment_points.len(),
        100,
        "all 100 valid spectra must produce annotated fragment points"
    );
}

#[test]
fn formally_charged_smiles_without_formula_produces_neutral_mass_and_fragments() {
    // Choline cation C5H14NO+ (exact neutral C5H13NO + H+, [M]+ corresponds to monoisotopic mass).
    let block = MgfBlock {
        index: 1,
        header: MgfHeader {
            smiles: Some("C[N+](C)(C)CCO".to_string()),
            adduct: Some("[M]+".to_string()),
            latest_precursor_mz: Some(104.106_990),
            ..MgfHeader::default()
        },
        peaks: vec![MgfPeak {
            mz: 104.106_990,
            intensity: Some(500.0),
        }],
        terminated: true,
    };
    let pts = fragment_points(&block);
    assert_eq!(
        pts.len(),
        1,
        "charged SMILES without FORMULA= must annotate its [M]+ peak: {pts:?}"
    );
    if let Some(p) = pts.first() {
        assert!(
            p.ppm.abs() < 5.0,
            "charged SMILES ppm error should be small, got {}",
            p.ppm
        );
    }
}

#[test]
fn covers_all_elements_adduct_fast_paths_and_top_peaks() {
    use std::collections::HashMap;

    use crate::adduct::{AdductFamily, resolve_adduct_mass_spec_cached};

    // Every ms_element_from_z arm using valid individual SMILES molecules.
    for smi in [
        "[H][H]", "B", "Br", "Cl", "F", "I", "[K+]", "[Na+]", "P", "[Se]", "[SiH4]", "C", "N", "O",
        "S",
    ] {
        let block = MgfBlock {
            index: 2,
            header: MgfHeader {
                smiles: Some(smi.to_string()),
                adduct: Some("[M+H]+".to_string()),
                latest_precursor_mz: Some(100.0),
                ..MgfHeader::default()
            },
            peaks: vec![MgfPeak {
                mz: 100.0,
                intensity: Some(10.0),
            }],
            terminated: true,
        };
        assert!(
            fragment_points(&block).len() <= 1,
            "bounded peaks for `{smi}`"
        );
    }

    let block_metal = MgfBlock {
        index: 3,
        header: MgfHeader {
            smiles: Some("[Fe]".to_string()),
            adduct: Some("[M+H]+".to_string()),
            latest_precursor_mz: Some(56.9),
            ..MgfHeader::default()
        },
        peaks: vec![MgfPeak {
            mz: 56.9,
            intensity: Some(10.0),
        }],
        terminated: true,
    };
    assert!(
        fragment_points(&block_metal).is_empty(),
        "unsupported element [Fe] yields no fragment formula"
    );

    // Canonical adduct fast paths & AdductFamily::from_label.
    let mut cache = HashMap::new();
    for label in [
        "[M-H]-", "M-H", "[M+K]+", "M+K", "[M+NH4]+", "M+NH4", "[M]+", "[M]-", "[M]2+",
    ] {
        assert!(
            resolve_adduct_mass_spec_cached(label, None, None, &mut cache).is_some(),
            "canonical adduct `{label}` must parse"
        );
    }
    assert_eq!(
        AdductFamily::from_label("[M]+"),
        AdductFamily::Other,
        "[M]+ maps to Other"
    );
    assert_eq!(
        AdductFamily::from_label("[M]-"),
        AdductFamily::Other,
        "[M]- maps to Other"
    );
    assert_eq!(
        AdductFamily::from_label("[M]2+"),
        AdductFamily::Other,
        "[M]2+ maps to Other"
    );

    // >30 peaks exercise select_nth_unstable_by + truncate(TOP_PEAKS); 0 peaks hit early return.
    let peaks_40: Vec<MgfPeak> = (0..40)
        .map(|i| MgfPeak {
            mz: 100.0 + f64::from(i),
            intensity: Some(f64::from(i + 1)),
        })
        .collect();
    let block_40 = MgfBlock {
        index: 4,
        header: MgfHeader {
            formula: Some("C8H10N4O2".to_string()),
            adduct: Some("[M+H]+".to_string()),
            latest_precursor_mz: Some(195.087_652),
            ..MgfHeader::default()
        },
        peaks: peaks_40,
        terminated: true,
    };
    drop(fragment_points(&block_40));
    let block_empty = MgfBlock {
        index: 5,
        header: MgfHeader {
            formula: Some("C8H10N4O2".to_string()),
            adduct: Some("[M+H]+".to_string()),
            latest_precursor_mz: Some(195.087_652),
            ..MgfHeader::default()
        },
        peaks: Vec::new(),
        terminated: true,
    };
    assert!(
        fragment_points(&block_empty).is_empty(),
        "empty peak list returns empty fragment points"
    );
}
