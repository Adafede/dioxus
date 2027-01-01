// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use crate::metrics::{ErrorMeasurement, MAX_PLOT_POINTS, SummaryTracker};
use crate::{AdductFamily, ErrorBucket, PrecursorStats};

#[test]
fn adduct_family_covers_all_categories() {
    assert_eq!(AdductFamily::from_label("[M+H]+"), AdductFamily::Protonated);
    assert_eq!(
        AdductFamily::from_label(" [m + h] + "),
        AdductFamily::Protonated
    );
    assert_eq!(
        AdductFamily::from_label("[M-H]-"),
        AdductFamily::Deprotonated
    );
    assert_eq!(
        AdductFamily::from_label("[M+NH4]+"),
        AdductFamily::AlkaliAmmonium
    );
    assert_eq!(
        AdductFamily::from_label("[M+Na]+"),
        AdductFamily::AlkaliAmmonium
    );
    assert_eq!(
        AdductFamily::from_label("[M+Mg]2+"),
        AdductFamily::MetalComplex
    );
    assert_eq!(
        AdductFamily::from_label("[M+Ca]2+"),
        AdductFamily::MetalComplex
    );
    assert_eq!(
        AdductFamily::from_label("[M+Fe]2+"),
        AdductFamily::MetalComplex
    );
    assert_eq!(AdductFamily::from_label("[M+Cl]-"), AdductFamily::Halide);
    assert_eq!(AdductFamily::from_label("[M+Br]-"), AdductFamily::Halide);
    assert_eq!(
        AdductFamily::from_label("[M+2Ca]4+"),
        AdductFamily::MetalComplex
    );
    assert_eq!(AdductFamily::from_label("[M+2Br]2-"), AdductFamily::Halide);
    assert_eq!(
        AdductFamily::from_label("[M+FormicAcid-H]-"),
        AdductFamily::Other
    );
    assert_eq!(
        AdductFamily::from_label("[M+AceticAcid-H]-"),
        AdductFamily::Other
    );
    assert_eq!(
        AdductFamily::from_label("[M+H-H2O]+"),
        AdductFamily::Protonated
    );
    assert_eq!(
        AdductFamily::from_label("[2M+H]+"),
        AdductFamily::Protonated
    );
    assert_eq!(
        AdductFamily::from_label("[M+2Na]2+"),
        AdductFamily::AlkaliAmmonium
    );
    assert_eq!(AdductFamily::from_label("[M+CH3COO]-"), AdductFamily::Other);
    assert_eq!(AdductFamily::from_label("[M+FA-H]-"), AdductFamily::Other);
}

#[test]
fn summary_tracker_handles_nan_and_small_streams_exactly() {
    let mut tracker = SummaryTracker::default();
    assert_eq!(tracker.median(), 0.0);
    tracker.push(f64::NAN);
    assert_eq!(tracker.median(), 0.0);
    tracker.push(10.0);
    assert_eq!(tracker.median(), 10.0);
    tracker.push(2.0);
    assert_eq!(tracker.median(), 6.0);
    tracker.push(7.0);
    assert_eq!(tracker.median(), 7.0);
    let summary = tracker.signed_summary();
    assert_eq!(summary.count, 3, "NaN excluded from the count");
    assert!((summary.mean - 19.0 / 3.0).abs() < 1e-12, "mean");
}

#[test]
fn record_error_updates_buckets_moments_median_and_sorting_helpers() {
    let mut stats = PrecursorStats::default();
    let samples = [
        (0.000_05, 0.25, AdductFamily::Protonated, 200.0, None, None),
        (
            0.000_3,
            0.8,
            AdductFamily::Deprotonated,
            300.0,
            Some("C"),
            Some("CH4"),
        ),
        (
            0.000_8,
            3.0,
            AdductFamily::AlkaliAmmonium,
            400.0,
            Some("CC"),
            Some("C2H6"),
        ),
        (
            0.003_0,
            8.0,
            AdductFamily::MetalComplex,
            500.0,
            Some("CCC"),
            Some("C3H8"),
        ),
        (
            0.020_0,
            25.0,
            AdductFamily::Halide,
            800.0,
            Some("CCCC"),
            Some("C4H10"),
        ),
    ];
    for (abs_da, abs_ppm, family, pepmass, smiles, formula) in samples {
        stats.record_error(ErrorMeasurement {
            abs_error_da: abs_da,
            abs_ppm,
            adduct_family: family,
            ppm_error: abs_ppm,
            signed_error_da: abs_da,
            pepmass_header: pepmass,
            ms2_precursor_peak: Some(pepmass),
            smiles,
            calculated_mass: Some(pepmass - 1.0),
            expected_mass: Some(pepmass - abs_da),
            adduct: None,
            formula,
        });
    }
    assert_eq!(stats.spectra, 5);
    assert_eq!(stats.cumulative_bucket_count(ErrorBucket::Within0_1Mda), 1);
    assert_eq!(stats.cumulative_bucket_count(ErrorBucket::Within0_5Mda), 2);
    assert_eq!(stats.cumulative_bucket_count(ErrorBucket::Within1Mda), 3);
    assert_eq!(stats.cumulative_bucket_count(ErrorBucket::Within5Mda), 4);
    assert_eq!(stats.cumulative_bucket_count(ErrorBucket::Above5Mda), 1);
    assert_eq!(stats.cumulative_bucket_count(ErrorBucket::Within10Ppm), 4);
    assert_eq!(stats.cumulative_bucket_count(ErrorBucket::Above10Ppm), 1);
    assert_eq!(stats.observed_precursor_min, 200.0);
    assert_eq!(stats.observed_precursor_max, 800.0);
    stats.finalize();
    assert_eq!(stats.observed_precursor_median, 400.0);
    assert_eq!(stats.sorted_high_error_smiles().len(), 1);
    assert_eq!(stats.sorted_high_error_smiles()[0].0, "CCCC");

    let mut even_hits = 0usize;
    let mut odd_hits = 0usize;
    for seen in 10_000..10_200usize {
        if crate::numeric::reservoir_index(seen).is_multiple_of(2) {
            even_hits += 1;
        } else {
            odd_hits += 1;
        }
    }
    assert!(
        even_hits > 50 && odd_hits > 50,
        "SplitMix64 reservoir_index must hit both parities for even stream lengths: even={even_hits}, odd={odd_hits}"
    );
}

#[test]
fn error_unit_buckets_and_sorted_warning_ties_are_deterministic() {
    use crate::ErrorUnit;
    assert_eq!(ErrorUnit::Mda.as_str(), "mDa", "mDa label");
    assert_eq!(ErrorUnit::Ppm.as_str(), "ppm", "ppm label");
    assert_eq!(
        ErrorUnit::Mda.plot_thresholds(),
        &[0.1, 0.5, 1.0, 5.0],
        "mDa thresholds"
    );
    assert_eq!(
        ErrorUnit::Ppm.plot_thresholds(),
        &[0.5, 1.0, 5.0, 10.0],
        "ppm thresholds"
    );

    for (idx, bucket) in ErrorBucket::ALL.iter().enumerate() {
        assert!(!bucket.label().is_empty(), "bucket label non-empty");
        assert_eq!(
            bucket.severity_level(),
            idx % 5,
            "severity level cycles 0..=4"
        );
    }

    let mut stats = PrecursorStats::default();
    stats.unparsed_smiles_warnings.insert(
        "Z".to_string(),
        crate::WarningDetail {
            count: 2,
            formula: None,
        },
    );
    stats.unparsed_smiles_warnings.insert(
        "A".to_string(),
        crate::WarningDetail {
            count: 2,
            formula: Some("CH4".to_string()),
        },
    );
    stats.unrecognized_adducts.insert("[M+B]+".to_string(), 3);
    stats.unrecognized_adducts.insert("[M+A]+".to_string(), 3);
    assert_eq!(
        stats
            .sorted_unparsed_warnings()
            .iter()
            .map(|(k, _)| *k)
            .collect::<Vec<_>>(),
        vec!["A", "Z"],
        "tied warning counts sort lexicographically"
    );
    assert_eq!(
        stats.sorted_unrecognized_adducts(),
        vec![("[M+A]+", 3), ("[M+B]+", 3)],
        "tied adduct counts sort lexicographically"
    );
}

#[test]
fn rms_accumulation_preserves_precision_over_long_streams() {
    let mut const_stats = PrecursorStats::default();
    let da_val = 0.000_123_456_789;
    let ppm_val = 1.234_567_89;
    for _ in 0..10_000 {
        const_stats.record_error(ErrorMeasurement {
            abs_error_da: da_val,
            abs_ppm: ppm_val,
            adduct_family: AdductFamily::Protonated,
            ppm_error: ppm_val,
            signed_error_da: da_val,
            pepmass_header: 500.0,
            ms2_precursor_peak: Some(500.0),
            smiles: None,
            calculated_mass: Some(500.0),
            expected_mass: Some(500.0),
            adduct: None,
            formula: None,
        });
    }
    super::assert_close(
        const_stats.abs_error_da_rms,
        da_val,
        1e-16,
        "constant stream Da RMS must not drift",
    );
    super::assert_close(
        const_stats.abs_error_ppm_rms,
        ppm_val,
        1e-13,
        "constant stream ppm RMS must not drift",
    );

    let mut mixed_stats = PrecursorStats::default();
    for val in [1.0, 2.0, 3.0] {
        mixed_stats.record_error(ErrorMeasurement {
            abs_error_da: val,
            abs_ppm: val * 10.0,
            adduct_family: AdductFamily::Protonated,
            ppm_error: val * 10.0,
            signed_error_da: val,
            pepmass_header: 500.0,
            ms2_precursor_peak: Some(500.0),
            smiles: None,
            calculated_mass: Some(500.0),
            expected_mass: Some(500.0),
            adduct: None,
            formula: None,
        });
    }
    super::assert_close(
        mixed_stats.abs_error_da_rms,
        (14.0_f64 / 3.0).sqrt(),
        1e-14,
        "mixed stream Da RMS",
    );
    super::assert_close(
        mixed_stats.abs_error_ppm_rms,
        (1400.0_f64 / 3.0).sqrt(),
        1e-12,
        "mixed stream ppm RMS",
    );
}

#[test]
fn high_error_smiles_tracks_strict_max_and_preserves_ties() -> Result<(), Box<dyn std::error::Error>>
{
    let make_err = |abs_da: f64, abs_ppm: f64, pepmass: f64| ErrorMeasurement {
        abs_error_da: abs_da,
        abs_ppm,
        adduct_family: AdductFamily::Protonated,
        ppm_error: abs_ppm,
        signed_error_da: abs_da,
        pepmass_header: pepmass,
        ms2_precursor_peak: Some(pepmass),
        smiles: Some("CCO"),
        calculated_mass: Some(46.041_865),
        expected_mass: Some(47.049_141),
        adduct: Some("[M+H]+"),
        formula: Some("C2H6O"),
    };

    let mut stats = PrecursorStats::default();
    stats.record_error(make_err(0.50, 100.0, 500.5));
    // Equal abs_error_da must increment count without overwriting the first max metadata.
    stats.record_error(make_err(0.50, 999.0, 999.5));
    let tie_entry = stats
        .high_error_smiles
        .get("CCO")
        .ok_or("CCO exceeded high-error threshold")?;
    assert_eq!(tie_entry.count, 2, "tie must increment occurrence count");
    assert_eq!(
        tie_entry.max_abs_error_ppm,
        Some(100.0),
        "tie must not overwrite max_abs_error_ppm"
    );
    assert_eq!(
        tie_entry.observed_precursor_mz,
        Some(500.5),
        "tie must not overwrite observed_precursor_mz"
    );
    assert_eq!(
        tie_entry.adduct.as_deref(),
        Some("[M+H]+"),
        "adduct should be tracked on high-error SMILES"
    );

    // Strictly greater error updates max fields; smaller error leaves max unchanged.
    let mut larger_err = make_err(0.80, 200.0, 600.8);
    larger_err.adduct = Some("[M+Na]+");
    stats.record_error(larger_err);
    stats.record_error(make_err(0.20, 50.0, 300.2));
    let final_entry = stats
        .high_error_smiles
        .get("CCO")
        .ok_or("CCO remains tracked")?;
    assert_eq!(final_entry.count, 4, "all high-error hits counted");
    assert_eq!(
        final_entry.max_abs_error_da, 0.80,
        "strictly larger error becomes max"
    );
    assert_eq!(
        final_entry.max_abs_error_ppm,
        Some(200.0),
        "ppm updated with new max"
    );
    assert_eq!(
        final_entry.observed_precursor_mz,
        Some(600.8),
        "observed precursor updated with new max"
    );
    assert_eq!(
        final_entry.adduct.as_deref(),
        Some("[M+Na]+"),
        "adduct updated with new max"
    );
    Ok(())
}

#[test]
fn numeric_helpers_running_means_and_band_boundaries_hold() {
    use crate::numeric::{da_to_ppm, floor_to_usize, reservoir_index};
    use crate::tests::assert_close;

    assert_eq!(floor_to_usize(-1.0), 0, "negative float floors to 0");
    assert_eq!(floor_to_usize(0.0), 0, "zero floors to 0");
    assert_eq!(floor_to_usize(f64::NAN), 0, "NaN floors to 0");
    assert_eq!(floor_to_usize(f64::INFINITY), 0, "inf floors to 0");
    assert_eq!(floor_to_usize(3.9), 3, "positive float floors to integer");
    assert_eq!(da_to_ppm(0.01, 0.0), 0.0, "zero reference m/z yields 0 ppm");
    assert_eq!(
        da_to_ppm(0.01, -500.0),
        0.0,
        "negative reference m/z yields 0 ppm"
    );

    let seen = 10_000usize;
    let idx = reservoir_index(seen);
    assert!(idx < seen, "reservoir_index must lie within 0..seen");

    let mut stats = PrecursorStats::default();
    let sample = |da: f64, ppm: f64, mz: f64, smiles: Option<&'static str>| ErrorMeasurement {
        abs_error_da: da,
        abs_ppm: ppm,
        adduct_family: AdductFamily::Protonated,
        ppm_error: ppm,
        signed_error_da: da,
        pepmass_header: mz,
        ms2_precursor_peak: Some(mz),
        smiles,
        calculated_mass: Some(mz),
        expected_mass: Some(mz),
        adduct: None,
        formula: None,
    };

    // Non-finite inputs must be ignored completely.
    stats.record_error(sample(f64::NAN, 1.0, 100.0, None));
    stats.record_error(sample(0.001, f64::INFINITY, 100.0, None));
    stats.record_error(sample(0.001, 1.0, f64::NAN, None));
    assert_eq!(stats.spectra, 0, "non-finite observations must be ignored");

    // Exact boundary hits: 5.0 mDa (= 0.005 Da) and 10.0 ppm stay inside within_* bands.
    stats.record_error(sample(0.005, 10.0, 200.0, None));
    stats.record_error(sample(0.015, 30.0, 400.0, Some("CCO")));
    assert_eq!(stats.spectra, 2, "two finite observations recorded");
    assert_eq!(
        stats.within_5_mda, 1,
        "5.0 mDa boundary stays in within_5_mda"
    );
    assert_eq!(stats.above_5_mda, 1, "15.0 mDa goes to above_5_mda");
    assert_eq!(
        stats.within_10_ppm, 1,
        "10.0 ppm boundary stays in within_10_ppm"
    );
    assert_eq!(stats.above_10_ppm, 1, "30.0 ppm goes to above_10_ppm");
    assert_close(
        stats.observed_precursor_mean,
        300.0,
        1e-12,
        "observed precursor mean across 200 and 400",
    );
    assert_close(
        stats.abs_error_da_mean,
        0.01,
        1e-12,
        "abs error Da mean across 0.005 and 0.015",
    );
    assert_close(
        stats.abs_error_ppm_mean,
        20.0,
        1e-12,
        "abs error ppm mean across 10 and 30",
    );
}

fn measurement(smiles: &str, abs_error_da: f64, abs_ppm: f64) -> ErrorMeasurement<'_> {
    ErrorMeasurement {
        abs_error_da,
        abs_ppm,
        adduct_family: AdductFamily::Protonated,
        ppm_error: abs_ppm,
        signed_error_da: abs_error_da,
        pepmass_header: 200.0,
        ms2_precursor_peak: None,
        smiles: Some(smiles),
        calculated_mass: None,
        expected_mass: None,
        adduct: None,
        formula: None,
    }
}

#[test]
fn high_error_smiles_rank_by_worst_error_then_count_then_name() {
    let mut stats = PrecursorStats::default();
    for (smiles, da) in [
        ("O", 0.01),
        ("N", 0.02),
        ("CC", 0.02),
        ("C", 0.02),
        ("N", 0.01),
        ("S", 0.05),
    ] {
        stats.record_error(measurement(smiles, da, 50.0));
    }
    // At the 20 ppm threshold, not above it.
    stats.record_error(measurement("P", 0.09, 20.0));
    let ranked: Vec<_> = stats
        .sorted_high_error_smiles()
        .into_iter()
        .map(|(smiles, detail)| (smiles, detail.count))
        .collect();
    assert_eq!(ranked, [("S", 1), ("N", 2), ("C", 1), ("CC", 1), ("O", 1)]);
}

#[test]
fn plot_points_stay_capped_and_still_sample_later_spectra() {
    let mut stats = PrecursorStats::default();
    for _ in 0..MAX_PLOT_POINTS {
        stats.record_error(measurement("C", 0.001, 1.0));
    }
    for _ in 0..MAX_PLOT_POINTS {
        stats.record_error(measurement("C", 0.002, 2.0));
    }
    assert_eq!(stats.spectra, 2 * MAX_PLOT_POINTS);
    assert_eq!(stats.plot_points.len(), MAX_PLOT_POINTS);
    let later = stats
        .plot_points
        .iter()
        .filter(|point| point.signed_error_ppm > 1.5)
        .count();
    // A uniform sample holds about half of each.
    assert!(
        (MAX_PLOT_POINTS * 2 / 5..MAX_PLOT_POINTS * 3 / 5).contains(&later),
        "{later}"
    );
}
