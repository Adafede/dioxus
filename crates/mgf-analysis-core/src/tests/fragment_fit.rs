// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use mgf::{MgfBlock, MgfHeader, MgfPeak};

use crate::{
    FragmentPoint, LineIngestor, MAX_FRAGMENT_SPECTRA, cross_validated_fragment_fit,
    fragment_points,
};

fn caffeine(index: usize, shift_ppm: f64, header: MgfHeader) -> MgfBlock {
    let peaks = [
        (195.087_652, 100.0),
        (138.066_190, 80.0),
        (110.071_274, 20.0),
        (123.456_000, 10.0),
    ]
    .into_iter()
    .map(|(mz, intensity)| MgfPeak {
        mz: mz * shift_ppm.mul_add(1e-6, 1.0),
        intensity: Some(intensity),
    })
    .collect();
    MgfBlock {
        index,
        header,
        peaks,
        terminated: true,
    }
}

fn header(formula: Option<&str>, smiles: Option<&str>, adduct: &str) -> MgfHeader {
    MgfHeader {
        formula: formula.map(str::to_string),
        smiles: smiles.map(str::to_string),
        adduct: Some(adduct.to_string()),
        ..MgfHeader::default()
    }
}

#[test]
fn annotated_peaks_carry_their_error_against_the_formula() {
    let block = caffeine(7, 5.0, header(Some("C8H10N4O2"), None, "[M+H]+"));
    let points = fragment_points(&block);
    assert_eq!(points.len(), 3, "{points:?}");
    for p in &points {
        assert_eq!(p.spectrum, 7);
        assert!((p.ppm - 5.0).abs() < 0.05, "{p:?}");
    }
}

#[test]
fn smiles_stands_in_for_a_missing_formula() {
    let block = caffeine(
        1,
        0.0,
        header(None, Some("CN1C=NC2=C1C(=O)N(C(=O)N2C)C"), "[M+H]+"),
    );
    assert_eq!(fragment_points(&block).len(), 3);
}

#[test]
fn unknown_structure_adduct_or_charge_gives_no_points() {
    for h in [
        header(None, None, "[M+H]+"),
        header(Some("C8H10N4O2"), None, "[M+H]2+"),
        header(Some("C8H10N4O2"), None, "nonsense"),
        header(Some("C8H10N4O2"), None, "[M-CH4]+"),
        MgfHeader {
            formula: Some("C8H10N4O2".to_string()),
            ..MgfHeader::default()
        },
    ] {
        assert_eq!(fragment_points(&caffeine(1, 0.0, h)), Vec::new());
    }
}

#[test]
fn fit_is_cross_validated_by_spectrum() {
    // Error grows from 2 to 6 ppm over the m/z range, plus noise per spectrum.
    let points: Vec<FragmentPoint> = (0..30_u32)
        .flat_map(|s| {
            (0..6_u32).map(move |k| {
                let mz = 100.0 + 60.0 * f64::from(k);
                let noise = if s % 2 == 0 { 0.3 } else { -0.3 };
                FragmentPoint {
                    spectrum: s as usize,
                    mz,
                    ppm: 2.0 + mz / 100.0 + noise,
                }
            })
        })
        .collect();
    let Some(fit) = cross_validated_fragment_fit(&points, 5) else {
        unreachable!("30 spectra suffice for 5 folds");
    };
    assert_eq!((fit.points, fit.spectra, fit.folds), (180, 30, 5));
    assert!(fit.before_median_abs_ppm > 4.0);
    assert!(fit.held_out_median_abs_ppm < 0.5, "{fit:?}");
    assert!((fit.fit.slope - 0.01).abs() < 1e-3);
    assert_eq!(cross_validated_fragment_fit(&points, 1), None);
    let few: Vec<FragmentPoint> = points.iter().copied().filter(|p| p.spectrum < 10).collect();
    assert_eq!(cross_validated_fragment_fit(&few, 5), None);
}

#[test]
fn large_files_sample_fragment_spectra_from_the_whole_file() {
    let total = MAX_FRAGMENT_SPECTRA * 2;
    let mut ingestor = LineIngestor::new();
    for index in 0..total {
        ingestor.feed_block(&caffeine(
            index,
            0.0,
            header(Some("C8H10N4O2"), None, "[M+H]+"),
        ));
    }
    let stats = ingestor.finish();
    assert_eq!(
        stats.fragment_spectra, MAX_FRAGMENT_SPECTRA,
        "reservoir is full"
    );
    assert_eq!(stats.fragment_points.len(), 3 * MAX_FRAGMENT_SPECTRA);
    let late = stats
        .fragment_points
        .iter()
        .filter(|p| p.spectrum >= MAX_FRAGMENT_SPECTRA)
        .count();
    assert!(
        late > stats.fragment_points.len() / 4,
        "the second half of the file is sampled too: {late}"
    );
    assert!(
        stats
            .fragment_points
            .windows(2)
            .all(|w| w.first().map(|p| p.spectrum) <= w.get(1).map(|p| p.spectrum)),
        "points stay in file order"
    );
}
